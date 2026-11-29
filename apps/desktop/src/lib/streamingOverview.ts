import type { RuntimeStatus, StreamingState } from './api/contracts';

export function streamingOverview(state: StreamingState, runtime: RuntimeStatus | null) {
  if (state.headless?.game_running) return { title: 'Library game running', text: 'Your game is running on the private display. Closing the viewer leaves it running.', action: 'library-streams', label: 'View library stream' };
  if (state.host?.sessions.length) return { title: 'Host session active', text: 'Manage the active game session below, or close the viewer to disconnect without stopping the game.', action: 'host-sessions', label: 'View active sessions' };
  if (runtime?.building) return { title: 'Preparing streaming', text: runtime.job === 'probe' ? 'Checking the streaming runtime. Progress and diagnostics are available below.' : 'Building the streaming runtime. You can keep browsing Marquee.', action: null, label: '' };
  if (state.viewer.running) return { title: state.viewer.app_id === 'pairing' ? 'Finish pairing in the viewer' : 'Viewer open', text: 'The viewer runs on this computer. A viewer window alone does not confirm game playback.', action: 'streaming-viewer', label: 'View connection controls' };
  if (state.pending.length) return { title: 'A device is waiting to pair', text: 'Enter the four-digit PIN shown in Moonlight to connect the waiting device.', action: 'pair-device', label: 'Pair device' };
  if (!state.receiver_installed) return { title: 'Set up the viewer', text: 'Install the reference viewer on this computer to connect to a streaming host.', action: 'install-viewer', label: 'Install viewer' };
  if (state.host) return state.host.apps.length
    ? { title: 'Host connected', text: 'Choose a game offered by this host. Pair this viewer first if it has not connected before.', action: 'host-games', label: 'Browse host games' }
    : { title: 'Host connected · no games offered', text: 'This host has no configured games. Supported library games can publish their own session from the Stream action.', action: 'library', label: 'Open game library' };
  if (!runtime) return { title: 'Streaming status needs checking', text: 'Refresh to check the managed runtime before starting setup.', action: 'refresh', label: 'Check status' };
  if (runtime.error) return { title: 'Streaming runtime needs attention', text: 'Review the runtime error and diagnostics before retrying setup.', action: 'runtime-diagnostics', label: 'Review diagnostics' };
  if (!runtime.receipt) return { title: 'Prepare library streaming', text: 'Build the managed runtime used by supported library games. Advanced compatibility checks are available below.', action: 'build-runtime', label: 'Prepare runtime' };
  return { title: 'Start a stream from your library', text: 'Open a supported Genesis/BlastEm or Xbox 360/Xenia game and choose Stream. The prepared runtime is used to start a host for that game.', action: 'library', label: 'Open game library' };
}
