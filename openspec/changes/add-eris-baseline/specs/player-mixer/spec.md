# Spec Delta: player-mixer

## Purpose

Provides the live playback experience: a player with a mixer that lets
the user control volume and mute per stem and play along with the
selected tracks.

## ADDED Requirements

### Requirement: Player after separation

Once separation finishes, the application SHALL present a player
containing all produced stems.

#### Scenario: Run completes

- **WHEN** a separation run completes successfully
- **THEN** the player view opens listing every produced stem with playback controls

### Requirement: Per-track volume and mute

The player SHALL allow the user to adjust the volume of each stem
independently and to mute/unmute each stem. Changes SHALL take effect
during playback.

#### Scenario: Lower one stem while playing

- **WHEN** playback is active and the user lowers the volume of one stem
- **THEN** that stem's level changes immediately without affecting other stems or interrupting playback

#### Scenario: Mute a stem

- **WHEN** the user mutes a stem during playback
- **THEN** that stem becomes silent while the remaining unmuted stems continue playing

### Requirement: Live play-along playback

The player SHALL support continuous synchronized playback of all
unmuted stems at their configured levels, suitable for a musician
playing live along with the track.

#### Scenario: Play all stems together

- **WHEN** the user starts playback with several stems unmuted
- **THEN** all unmuted stems play in synchronized alignment from the same transport position

### Requirement: Transport controls

The player SHALL provide play, pause, stop, and seek (position
scrubbing) controls operating on the synchronized stem set.

#### Scenario: Seek during playback

- **WHEN** the user seeks to a different position while playing
- **THEN** all stems move to that position together and playback continues in sync

### Requirement: Mixer state persistence

Per-track volume and mute settings SHALL persist inside the workspace
for the project, so the configured mix can be restored later.

#### Scenario: Reopen the workspace

- **WHEN** the user reopens the same workspace and project
- **THEN** the previous volume/mute settings are restored

### Requirement: Audio device handling

When no usable audio output device is available, the application SHALL
report the "audio device not available" error class instead of failing
silently.

#### Scenario: No audio device

- **WHEN** playback is requested with no available output device
- **THEN** the application reports the audio-device-unavailable error with a comprehensible message