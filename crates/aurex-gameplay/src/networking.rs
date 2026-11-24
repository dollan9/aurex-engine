#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use aurex_core::{ChunkCoord, EngineError, EngineResult, EntityUuid};
use serde::{Deserialize, Serialize};

/// Network topology role of the current runtime session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NetRole {
    Standalone,
    ListenServer,
    DedicatedServer,
    Client,
}

impl NetRole {
    #[must_use]
    pub const fn has_authority(self) -> bool {
        matches!(
            self,
            Self::Standalone | Self::ListenServer | Self::DedicatedServer
        )
    }

    #[must_use]
    pub const fn is_server(self) -> bool {
        matches!(self, Self::ListenServer | Self::DedicatedServer)
    }
}

/// Chunk-based spatial interest filter for network replication.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterestArea {
    pub center_chunk: ChunkCoord,
    pub radius_chunks: i32,
}

impl InterestArea {
    #[must_use]
    pub fn new(center_chunk: ChunkCoord, radius_chunks: i32) -> Self {
        Self {
            center_chunk,
            radius_chunks: radius_chunks.max(0),
        }
    }

    #[must_use]
    pub fn contains(&self, chunk: ChunkCoord) -> bool {
        if chunk.layer != self.center_chunk.layer {
            return false;
        }
        let dx = (chunk.x - self.center_chunk.x).abs();
        let dz = (chunk.z - self.center_chunk.z).abs();
        dx.max(dz) <= self.radius_chunks
    }
}

/// Authoritative entity/component replication packet delivered to interested clients.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplicationPacket {
    pub sequence: u64,
    pub tick: u64,
    pub entity_id: EntityUuid,
    pub chunk: ChunkCoord,
    pub component_type: String,
    pub payload: serde_json::Value,
    pub authoritative: bool,
}

/// Client-proposed state mutation awaiting server-authoritative validation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClientAction {
    pub client_id: u64,
    pub entity_id: EntityUuid,
    pub chunk: ChunkCoord,
    pub component_type: String,
    pub payload: serde_json::Value,
}

/// Registered client state on an authoritative session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClientConnection {
    pub client_id: u64,
    pub interest: InterestArea,
    pub owned_entities: BTreeSet<EntityUuid>,
    pub inbox: VecDeque<ReplicationPacket>,
}

/// Loopback-capable authoritative multiplayer session supporting interest-filtered
/// chunk replication and ownership validation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NetworkSession {
    pub role: NetRole,
    pub tick: u64,
    pub next_sequence: u64,
    pub clients: BTreeMap<u64, ClientConnection>,
    pub authoritative_state:
        BTreeMap<EntityUuid, (ChunkCoord, BTreeMap<String, serde_json::Value>)>,
    pub outgoing_client_requests: VecDeque<ClientAction>,
}

impl NetworkSession {
    #[must_use]
    pub fn new(role: NetRole) -> Self {
        Self {
            role,
            tick: 0,
            next_sequence: 1,
            clients: BTreeMap::new(),
            authoritative_state: BTreeMap::new(),
            outgoing_client_requests: VecDeque::new(),
        }
    }

    pub fn advance_tick(&mut self) {
        self.tick = self.tick.saturating_add(1);
    }

    pub fn register_client(&mut self, client_id: u64, interest: InterestArea) -> EngineResult<()> {
        if !self.role.has_authority() {
            return Err(EngineError::permission_denied(
                "Only authoritative sessions can register clients",
            ));
        }
        if self.clients.contains_key(&client_id) {
            return Err(EngineError::already_exists(format!(
                "Client {client_id} is already registered"
            )));
        }
        self.clients.insert(
            client_id,
            ClientConnection {
                client_id,
                interest,
                owned_entities: BTreeSet::new(),
                inbox: VecDeque::new(),
            },
        );
        Ok(())
    }

    pub fn unregister_client(&mut self, client_id: u64) -> EngineResult<()> {
        if self.clients.remove(&client_id).is_none() {
            return Err(EngineError::not_found(format!(
                "Client {client_id} not found"
            )));
        }
        Ok(())
    }

    pub fn update_interest(&mut self, client_id: u64, interest: InterestArea) -> EngineResult<()> {
        let client = self
            .clients
            .get_mut(&client_id)
            .ok_or_else(|| EngineError::not_found(format!("Client {client_id} not registered")))?;
        client.interest = interest;
        Ok(())
    }

    pub fn grant_ownership(&mut self, client_id: u64, entity_id: EntityUuid) -> EngineResult<()> {
        if !self.role.has_authority() {
            return Err(EngineError::permission_denied(
                "Client sessions cannot grant entity ownership",
            ));
        }
        let client = self
            .clients
            .get_mut(&client_id)
            .ok_or_else(|| EngineError::not_found(format!("Client {client_id} not registered")))?;
        client.owned_entities.insert(entity_id);
        Ok(())
    }

    /// Submits a client action. On `Client` sessions it queues for server validation;
    /// on authoritative sessions it validates ownership and payload before replicating.
    pub fn submit_client_action(&mut self, action: ClientAction) -> EngineResult<usize> {
        if action.component_type.trim().is_empty() {
            return Err(EngineError::validation(
                "Replicated component_type cannot be empty",
            ));
        }
        if action.payload.is_null() {
            return Err(EngineError::validation(
                "Replicated component payload cannot be null",
            ));
        }
        if !self.role.has_authority() {
            self.outgoing_client_requests.push_back(action);
            return Ok(0);
        }

        if self.role.is_server() {
            let client = self.clients.get(&action.client_id).ok_or_else(|| {
                EngineError::permission_denied(format!(
                    "Unregistered client {} cannot mutate state",
                    action.client_id
                ))
            })?;
            if !client.owned_entities.contains(&action.entity_id) {
                return Err(EngineError::permission_denied(format!(
                    "Client {} does not own entity {}",
                    action.client_id, action.entity_id
                )));
            }
        }

        self.publish_authoritative_update(
            action.entity_id,
            action.chunk,
            action.component_type,
            action.payload,
        )
    }

    /// Publishes an authoritative entity update to all clients whose `InterestArea`
    /// contains `chunk`. Returns the number of client packets enqueued.
    pub fn publish_authoritative_update(
        &mut self,
        entity_id: EntityUuid,
        chunk: ChunkCoord,
        component_type: impl Into<String>,
        payload: serde_json::Value,
    ) -> EngineResult<usize> {
        if !self.role.has_authority() {
            return Err(EngineError::permission_denied(
                "Client session cannot publish authoritative replication updates",
            ));
        }
        let component_type = component_type.into();
        if component_type.trim().is_empty() {
            return Err(EngineError::validation(
                "Replicated component_type cannot be empty",
            ));
        }

        let entry = self
            .authoritative_state
            .entry(entity_id)
            .or_insert_with(|| (chunk, BTreeMap::new()));
        entry.0 = chunk;
        entry.1.insert(component_type.clone(), payload.clone());

        let seq = self.next_sequence;
        self.next_sequence = self.next_sequence.saturating_add(1);
        let packet = ReplicationPacket {
            sequence: seq,
            tick: self.tick,
            entity_id,
            chunk,
            component_type,
            payload,
            authoritative: true,
        };

        let mut delivered = 0usize;
        for client in self.clients.values_mut() {
            if client.interest.contains(chunk) {
                client.inbox.push_back(packet.clone());
                delivered += 1;
            }
        }
        Ok(delivered)
    }

    pub fn drain_client_inbox(&mut self, client_id: u64) -> EngineResult<Vec<ReplicationPacket>> {
        let client = self
            .clients
            .get_mut(&client_id)
            .ok_or_else(|| EngineError::not_found(format!("Client {client_id} not registered")))?;
        Ok(client.inbox.drain(..).collect())
    }

    /// Pumps queued client requests into an authoritative server session over loopback.
    pub fn pump_loopback_to_server(
        &mut self,
        server: &mut NetworkSession,
    ) -> Vec<EngineResult<usize>> {
        let mut results = Vec::new();
        while let Some(action) = self.outgoing_client_requests.pop_front() {
            results.push(server.submit_client_action(action));
        }
        results
    }
}
