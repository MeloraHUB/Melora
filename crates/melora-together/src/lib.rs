//! Platform-independent state and wire protocol for Melora Together.
//!
//! This crate deliberately contains no Spotify API client, audio transport, or server.
//! It models host-authoritative playback commands and snapshots; platform adapters
//! execute accepted commands through the player's existing local playback interface.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RoomId(pub String);

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PeerId(pub String);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackMetadata {
    /// Spotify URI is an identifier only; audio is never sent through this protocol.
    pub uri: String,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_ms: u64,
    pub artwork_url: Option<String>,
}

impl TrackMetadata {
    pub fn validate(&self) -> Result<(), RoomError> {
        if !self.uri.starts_with("spotify:track:") {
            return Err(RoomError::InvalidTrackUri);
        }
        if self.title.trim().is_empty() || self.artists.is_empty() || self.duration_ms == 0 {
            return Err(RoomError::InvalidTrackMetadata);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaybackStatus {
    #[default]
    Stopped,
    Playing,
    Paused,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackState {
    pub track: Option<TrackMetadata>,
    pub status: PlaybackStatus,
    pub position_ms: u64,
    /// Host clock timestamp in Unix milliseconds; receivers estimate drift from this.
    pub updated_at_ms: u64,
}

impl Default for PlaybackState {
    fn default() -> Self {
        Self {
            track: None,
            status: PlaybackStatus::Stopped,
            position_ms: 0,
            updated_at_ms: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostCommand {
    Play { track: TrackMetadata, position_ms: u64, issued_at_ms: u64 },
    Pause { position_ms: u64, issued_at_ms: u64 },
    Resume { position_ms: u64, issued_at_ms: u64 },
    Seek { position_ms: u64, issued_at_ms: u64 },
    Next { issued_at_ms: u64 },
    Previous { issued_at_ms: u64 },
    Stop { issued_at_ms: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandEnvelope {
    pub room_id: RoomId,
    pub sender: PeerId,
    /// Monotonically increasing per-host command sequence.
    pub sequence: u64,
    pub command: HostCommand,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Participant {
    pub peer_id: PeerId,
    pub display_name: String,
    pub role: ParticipantRole,
    pub connected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParticipantRole {
    Host,
    Listener,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomSnapshot {
    pub room_id: RoomId,
    pub host: PeerId,
    pub revision: u64,
    pub last_command_sequence: u64,
    pub playback: PlaybackState,
    pub participants: Vec<Participant>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoomError {
    WrongRoom,
    NotHost,
    StaleCommand,
    InvalidTrackUri,
    InvalidTrackMetadata,
    NoCurrentTrack,
}

impl fmt::Display for RoomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for RoomError {}

/// Authoritative in-memory room state. Transport adapters must authenticate the peer
/// identity before passing an envelope to this type.
#[derive(Clone, Debug)]
pub struct RoomState {
    snapshot: RoomSnapshot,
}

impl RoomState {
    pub fn new(room_id: RoomId, host: PeerId, display_name: impl Into<String>) -> Self {
        let participant = Participant {
            peer_id: host.clone(),
            display_name: display_name.into(),
            role: ParticipantRole::Host,
            connected: true,
        };
        Self {
            snapshot: RoomSnapshot {
                room_id,
                host,
                revision: 0,
                last_command_sequence: 0,
                playback: PlaybackState::default(),
                participants: vec![participant],
            },
        }
    }

    pub fn snapshot(&self) -> &RoomSnapshot {
        &self.snapshot
    }

    pub fn add_listener(&mut self, peer_id: PeerId, display_name: impl Into<String>) {
        if let Some(existing) = self.snapshot.participants.iter_mut().find(|p| p.peer_id == peer_id) {
            existing.display_name = display_name.into();
            existing.role = ParticipantRole::Listener;
            existing.connected = true;
            return;
        }
        self.snapshot.participants.push(Participant {
            peer_id,
            display_name: display_name.into(),
            role: ParticipantRole::Listener,
            connected: true,
        });
        self.snapshot.revision = self.snapshot.revision.saturating_add(1);
    }

    pub fn set_connected(&mut self, peer_id: &PeerId, connected: bool) {
        if let Some(participant) = self.snapshot.participants.iter_mut().find(|p| &p.peer_id == peer_id) {
            if participant.connected != connected {
                participant.connected = connected;
                self.snapshot.revision = self.snapshot.revision.saturating_add(1);
            }
        }
    }

    /// Reconnection is snapshot-based: a returning listener receives the latest
    /// authoritative state rather than replaying an unbounded command backlog.
    pub fn reconnect_snapshot(&self, peer_id: &PeerId) -> Option<RoomSnapshot> {
        self.snapshot.participants.iter()
            .any(|p| &p.peer_id == peer_id && p.role == ParticipantRole::Listener)
            .then(|| self.snapshot.clone())
    }

    pub fn apply(&mut self, envelope: CommandEnvelope) -> Result<&RoomSnapshot, RoomError> {
        if envelope.room_id != self.snapshot.room_id {
            return Err(RoomError::WrongRoom);
        }
        if envelope.sender != self.snapshot.host {
            return Err(RoomError::NotHost);
        }
        if envelope.sequence <= self.snapshot.last_command_sequence {
            return Err(RoomError::StaleCommand);
        }

        let playback = &mut self.snapshot.playback;
        match envelope.command {
            HostCommand::Play { track, position_ms, issued_at_ms } => {
                track.validate()?;
                playback.position_ms = position_ms.min(track.duration_ms);
                playback.track = Some(track);
                playback.status = PlaybackStatus::Playing;
                playback.updated_at_ms = issued_at_ms;
            }
            HostCommand::Pause { position_ms, issued_at_ms } => {
                if playback.track.is_none() { return Err(RoomError::NoCurrentTrack); }
                playback.position_ms = position_ms;
                playback.status = PlaybackStatus::Paused;
                playback.updated_at_ms = issued_at_ms;
            }
            HostCommand::Resume { position_ms, issued_at_ms } => {
                if playback.track.is_none() { return Err(RoomError::NoCurrentTrack); }
                playback.position_ms = position_ms;
                playback.status = PlaybackStatus::Playing;
                playback.updated_at_ms = issued_at_ms;
            }
            HostCommand::Seek { position_ms, issued_at_ms } => {
                let duration = playback.track.as_ref().ok_or(RoomError::NoCurrentTrack)?.duration_ms;
                playback.position_ms = position_ms.min(duration);
                playback.updated_at_ms = issued_at_ms;
            }
            HostCommand::Next { issued_at_ms } | HostCommand::Previous { issued_at_ms } => {
                playback.status = PlaybackStatus::Stopped;
                playback.track = None;
                playback.position_ms = 0;
                playback.updated_at_ms = issued_at_ms;
            }
            HostCommand::Stop { issued_at_ms } => {
                playback.status = PlaybackStatus::Stopped;
                playback.position_ms = 0;
                playback.updated_at_ms = issued_at_ms;
            }
        }
        self.snapshot.last_command_sequence = envelope.sequence;
        self.snapshot.revision = self.snapshot.revision.saturating_add(1);
        Ok(&self.snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> TrackMetadata {
        TrackMetadata {
            uri: "spotify:track:0123456789012345678901".into(),
            title: "Test track".into(),
            artists: vec!["Test artist".into()],
            album: Some("Test album".into()),
            duration_ms: 180_000,
            artwork_url: None,
        }
    }

    fn envelope(sender: &PeerId, sequence: u64, command: HostCommand) -> CommandEnvelope {
        CommandEnvelope {
            room_id: RoomId("room-1".into()),
            sender: sender.clone(),
            sequence,
            command,
        }
    }

    #[test]
    fn host_can_start_track_and_listener_receives_state() {
        let host = PeerId("host".into());
        let listener = PeerId("listener".into());
        let mut room = RoomState::new(RoomId("room-1".into()), host.clone(), "Host");
        room.add_listener(listener.clone(), "Listener");
        room.apply(envelope(&host, 1, HostCommand::Play {
            track: track(), position_ms: 0, issued_at_ms: 100,
        })).unwrap();

        let snapshot = room.reconnect_snapshot(&listener).unwrap();
        assert_eq!(snapshot.playback.status, PlaybackStatus::Playing);
        assert_eq!(snapshot.playback.track.unwrap().title, "Test track");
    }

    #[test]
    fn listeners_cannot_control_playback() {
        let host = PeerId("host".into());
        let listener = PeerId("listener".into());
        let mut room = RoomState::new(RoomId("room-1".into()), host, "Host");
        room.add_listener(listener.clone(), "Listener");
        let result = room.apply(envelope(&listener, 1, HostCommand::Stop { issued_at_ms: 200 }));
        assert_eq!(result.unwrap_err(), RoomError::NotHost);
    }

    #[test]
    fn stale_and_duplicate_commands_are_rejected() {
        let host = PeerId("host".into());
        let mut room = RoomState::new(RoomId("room-1".into()), host.clone(), "Host");
        let command = HostCommand::Play { track: track(), position_ms: 0, issued_at_ms: 100 };
        room.apply(envelope(&host, 4, command.clone())).unwrap();
        assert_eq!(room.apply(envelope(&host, 4, command)).unwrap_err(), RoomError::StaleCommand);
    }

    #[test]
    fn seek_is_clamped_to_track_duration() {
        let host = PeerId("host".into());
        let mut room = RoomState::new(RoomId("room-1".into()), host.clone(), "Host");
        room.apply(envelope(&host, 1, HostCommand::Play {
            track: track(), position_ms: 0, issued_at_ms: 100,
        })).unwrap();
        room.apply(envelope(&host, 2, HostCommand::Seek {
            position_ms: 500_000, issued_at_ms: 200,
        })).unwrap();
        assert_eq!(room.snapshot().playback.position_ms, 180_000);
    }

    #[test]
    fn reconnect_returns_latest_snapshot_and_marks_disconnects() {
        let host = PeerId("host".into());
        let listener = PeerId("listener".into());
        let mut room = RoomState::new(RoomId("room-1".into()), host, "Host");
        room.add_listener(listener.clone(), "Listener");
        room.set_connected(&listener, false);
        assert!(!room.snapshot().participants[1].connected);
        let snapshot = room.reconnect_snapshot(&listener).unwrap();
        assert_eq!(snapshot.revision, room.snapshot().revision);
    }

    #[test]
    fn invalid_track_metadata_is_rejected() {
        let host = PeerId("host".into());
        let mut room = RoomState::new(RoomId("room-1".into()), host.clone(), "Host");
        let mut invalid = track();
        invalid.uri = "spotify:album:bad".into();
        assert_eq!(room.apply(envelope(&host, 1, HostCommand::Play {
            track: invalid, position_ms: 0, issued_at_ms: 100,
        })).unwrap_err(), RoomError::InvalidTrackUri);
    }

    #[test]
    fn protocol_round_trips_as_json() {
        let host = PeerId("host".into());
        let command = envelope(&host, 7, HostCommand::Play {
            track: track(), position_ms: 42, issued_at_ms: 99,
        });
        let encoded = serde_json::to_vec(&command).unwrap();
        let decoded: CommandEnvelope = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(decoded, command);
    }
}
