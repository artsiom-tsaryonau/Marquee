export interface AppError {
  code: string;
  message: string;
  context?: unknown;
}

export interface StorageUsage {
  bytes: number; files: number; skipped_links: number; skipped_special: number; incomplete: boolean;
}
export interface StorageLocation {
  id: string; category: string; label: string; path: string;
  resolved: string | null; exists: boolean; free_bytes: number | null;
  usage: StorageUsage | null; note: string;
}
export interface SaveSnapshot {
  id: string;
  scope: string;
  created_at: string;
  bytes: number;
  files: number;
}
export interface StorageSnapshot {
  collection_root: string | null; bios_inbox: string | null;
  locations: StorageLocation[]; scanning: boolean; measured_at: string | null;
}
export interface StorageMovePlan {
  id: string; stage: string; source: string; destination: string; bytes: number;
  files: number; receipt_ids: string[]; free_bytes: number | null;
}
export interface StorageMoveStatus {
  running: boolean; action: string | null; error: AppError | null;
  plan: StorageMovePlan | null; games: {id: string; title: string}[];
  manager_running: boolean; manager_stopping: boolean;
}

export interface PurpleStatus {
  installed: boolean;
  ready: boolean;
  busy: boolean;
  running: boolean;
  message: string;
  error: string | null;
  prefix: string;
  log_path: string;
  runtime: string | null;
  aion2_verified: boolean;
}

export interface LibraryRoot {
  id: string;
  path: string;
  kind: 'folder';
  system: string;
  label: string | null;
  status: 'online' | 'offline';
  last_scan_at: string | null;
}

export interface GameVersions {
  selected: string;
  options: { id: string; label: string }[];
}

export interface Edition {
  runner_override?: string | null;
  versions?: GameVersions | null;
  id: string;
  system: string;
  title: string;
  scan_title: string;
  display_title: string | null;
  favorite: boolean;
  media_id: string | null;
  last_played_at: string | null;
  playtime_seconds: number;
  play_count: number;
  imported_at: string;
  missing: boolean;
  serial: string | null;
  region: string | null;
  cover_path: string | null;
  cover_small?: string | null;
  info?: GameInfo | null;
  /** `wishlist` or `owned` for a game that has no files yet. */
  wanted?: 'wishlist' | 'owned' | null;
  /** Where the installer of a game that is not installed is kept. */
  installer?: string | null;
  /** For a later disc of a multi-disc game: the first disc's edition. */
  disc_of?: string | null;
  /** On the first disc of a multi-disc game: how many discs it has. */
  disc_count?: number;
}

/** Genre, year, developer, publisher, players and description, from libretro and TheGamesDB. */
export interface GameInfo {
  genre: string | null;
  year: number | null;
  developer: string | null;
  publisher: string | null;
  players: number | null;
  description: string | null;
  source: string;
}

export interface MediaFile {
  id: string;
  edition_id: string;
  kind: string;
  path: string;
  size_bytes: number;
  mtime: number;
  serial: string | null;
  serial_raw: string | null;
  region: string | null;
  available: boolean;
  skip_reason: string | null;
}

export interface HeadlessStatus {
  supported: boolean; ready: boolean; reason: string | null; busy: boolean;
  error: AppError | null; host_running: boolean; game_running: boolean;
  active_edition_id: string | null; app_id: string | null; host_error: string | null;
}

export interface Runner {
  id: string;
  kind: 'pcsx2' | 'duckstation' | 'emulator' | 'fake';
  systems?: string[];
  display_name: string;
  command: string[];
  bios_state: 'missing' | 'unverified' | 'launch_tested';
  bios_hint: string | null;
  source: string;
  available: boolean;
  /** Titles this runner is made for; empty or absent for a general one. */
  titles?: string[];
  /** The emulator's default keys, when Marquee knows them. */
  keyboard?: string | null;
}

export interface Session {
  id: string;
  edition_id: string;
  runner_id: string;
  started_at: string;
  ended_at: string | null;
  duration_seconds: number | null;
  exit_code: number | null;
  state: 'running' | 'ended' | 'failed';
  error: string | null;
  port_id?: string | null;
  mode?: 'local' | 'stream';
}

export interface SkipCount {
  kind: string;
  count: number;
}

/** What `identify_add` says one file or game folder is (`crates/core/src/add.rs`). */
export interface AddPlan {
  path: string;
  route: 'unpack' | 'copy_game' | 'copy_files' | 'import_package' | 'install_ps3' | 'unpack_pkg' | 'xbox360_arcade' | 'in_library' | 'refused' | 'unknown';
  system: string | null;
  title: string | null;
  id: string | null;
  bytes: number;
  needs_confirmation: boolean;
  /** What the game still lacks to play. */
  setup: SetupNeed[];
  note: string;
}
/** `crates/core/src/setup.rs`. */
export interface SetupNeed { id: string; kind: 'emulator' | 'build' | 'firmware'; name: string; why: string; ready: boolean; required: boolean; automatic: boolean }
export interface GameSetup { system: string; title_id: string; needs: SetupNeed[] }
export interface SetupStatus { running: boolean; subject: string | null; step: string | null; error: { message: string } | null; finished: string[] }
export interface AddReport { plan: AddPlan; changed: boolean; message: string; source_removed: boolean }
export interface AddOptions { deleteSource: boolean; allowInstall: boolean }

export type PreparationState = 'awaiting_review' | 'preparing' | 'interrupted' | 'awaiting_library' | 'registered' | 'failed' | 'cancelled';
export interface PreparationJob {
  torrent_source?: { info_hash: string; name: string; relative_path: string; download_directory: string; artifact: { filename: string; bytes: number; sha256: string; content_verified: boolean }; piece_verified: boolean };
  browser_source?: { browser_job_id: string; selection: { provider: string; title: string }; artifact: { filename: string; bytes: number; sha256: string; content_verified: boolean } };
  id: string;
  source: string;
  source_size: number;
  source_sha256: string;
  destination: string;
  plan: { system: string; files: { path: string; size: number }[]; keep_archive: boolean; required_bytes: number };
  review_token: string;
  state: PreparationState;
  attempt: number;
  error: string | null;
  error_code: string | null;
  receipt: { id: string; recipe: string; content_verified: boolean } | null;
  edition_ids: string[];
  created_at: string;
  updated_at: string;
}

export interface ScanReport {
  scanned: number;
  added: number;
  updated: number;
  skipped_unsupported: number;
  skipped_by_kind: SkipCount[];
  unresolved_serial: number;
  missing: number;
  warnings?: string[];
}

export interface Settings {
  last_root: string | null;
  last_collection: string | null;
  last_focus: string | null;
  selected_runner_id: string | null;
  selected_runner_ids?: Record<string, string>;
  display_mode?: 'window' | 'fullscreen';
  torrents?: TorrentSettings;
}

/** Optional device-to-device library transfer. Off by default. */
export interface TorrentSettings {
  enabled: boolean;
  trackers?: boolean;
  dht?: boolean;
  /** Let other devices download from this one. */
  seeding: boolean;
  /** KiB/s, 0 = unlimited. */
  upload_kbps: number;
  download_kbps: number;
  /** Legacy field; LAN-only transfers require null. */
  proxy?: string | null;
}

export interface TransferItem {
  info_hash: string;
  name: string;
  download_bps?: number;
  upload_bps?: number;
  peers?: number;
  kind: 'share' | 'get';
  edition_id: string | null;
  /** The console of a game, or `film`. */
  system?: string | null;
  state: 'preparing' | 'checking' | 'downloading' | 'sharing' | 'seeding' | 'source_missing' | 'complete' | 'paused' | 'error' | 'starting';
  files_present?: boolean | null;
  directory?: string;
  public?: boolean;
  downloaded: number;
  total: number;
  uploaded: number;
  /** Paste this on another device to get the game or film from this one. */
  link: string | null;
  error: string | null;
  /** Set until the library has taken in a finished download. */
  publication?: unknown;
}

export interface TransferStatus {
  enabled: boolean;
  seeding: boolean;
  /** Private device-sharing listener, for example 0.0.0.0:51413. Absent while sharing is off. */
  private_listen?: string | null;
  items: TransferItem[];
}

export interface TorrentArtifact { path: string; size: number; supported: boolean; reason: string | null; preparation_id: string | null }
export interface TorrentDownload { info_hash: string; name: string; directory: string; available: boolean; error: string | null; files: TorrentArtifact[] }
export interface TorrentReview {
  preparation_files?: { path: string; size: number; supported: boolean; reason: string | null }[];
  info_hash: string;
  name: string;
  total: number;
  files: { path: string; size: number }[];
  tracker_count: number;
  private: boolean;
  review_token: string;
  directory: string;
}

export interface SystemSummary {
  id: string;
  display_name: string;
  emulator?: string | null;
  alternative_emulators: string[];
  supported_extensions: string[];
}

export interface LibrarySnapshot {
  catalogue?: CatalogueSnapshot;
  systems?: SystemSummary[];
  roots: LibraryRoot[];
  editions: Edition[];
  media: MediaFile[];
  runners: Runner[];
  sessions: Session[];
  settings: Settings;
}

export type CoreEvent =
  | { type: 'scan_started'; root_id: string }
  | { type: 'scan_progress'; scanned: number; added: number }
  | { type: 'scan_finished'; report: ScanReport }
  | { type: 'session_started'; session: Session }
  | { type: 'session_ended'; session: Session }
  | { type: 'session_failed'; session: Session }
  | { type: 'preferences_changed' }
  | { type: 'computers_changed' }
  | { type: 'library_changed' }
  | { type: 'launchers_changed' }
  | { type: 'lutris_changed' }
  | { type: 'tool_install_started'; tool_id: string; channel: string }
  | { type: 'tool_install_progress'; tool_id: string; message: string }
  | { type: 'tool_install_finished'; tool_id: string; runner_id: string | null }
  | { type: 'tool_install_failed'; tool_id: string; message: string }
  | { type: 'port_progress'; port_id: string; message: string }
  | { type: 'artwork_finished'; media_added?: number; info_updated?: number; fetched: number; skipped: number; failed: number };

export interface GameHistory {
  sessions: Session[];
  week_seconds: number;
  stream_seconds?: number;
}
export interface PlaySummary {
  week_seconds: number;
}
export interface XeniaSaves {
  title_id: string | null;
  folders: { relative: string; modified_at: string }[];
}

export interface PortInfo {
  id: string;
  name: string;
  game: string;
  family: string;
  platform: string;
  upstream: string;
  requirement: string;
  installed_version: string | null;
  latest_version: string | null;
  status: 'not_installed' | 'ready' | 'needs-rom' | 'needs-data' | 'update' | 'review';
  playtime_seconds?: number;
  play_count?: number;
  last_played_at?: string | null;
  folder: string | null;
  job?: { state: string; message: string; error_code: string | null } | null;
}

/** One configurable key. The UI never receives the secret itself, only a masked preview. */
export interface KeyInfo {
  id: string;
  env: string;
  label: string;
  description: string;
  help: string;
  used_by: string;
  secret: boolean;
  /** Where the active value comes from: saved in Marquee, the environment, a .env file, or nowhere. */
  source: 'app' | 'env' | 'dot_env' | 'none';
  set: boolean;
  preview: string | null;
}

export interface LutrisConfig {
  enabled: boolean;
  include_owned: boolean;
  database_path: string | null;
  launcher_id: string;
}
export interface LutrisGame {
  id: string; name: string; service: string; store_id: string | null;
  lutris_id: number | null; runner: string | null; platform: string;
  installed: boolean; available: boolean; playtime_minutes: number;
}
export interface LutrisSnapshot {
  config: LutrisConfig;
  detected_paths: string[];
  database_path: string | null;
  games: LutrisGame[];
  cached_by_service: Record<string, number>;
  configured_count: number;
  installed_count: number;
  warnings: string[];
}

export interface LauncherConfig {
  id: string;
  name: string;
  executable: string;
  args: string[];
  working_directory: string | null;
  pinned: boolean;
}
export interface LauncherInfo extends LauncherConfig {
  configured: boolean;
  available: boolean;
  status: string;
}


export interface FirmwareStatus { name: string; required: boolean; present: boolean; path: string | null; note: string }

export interface EmulatorProfileOptions { renderer: 'Automatic' | 'Vulkan' | 'OpenGL' | 'Software'; resolution_scale: number; vsync: boolean }
export interface EmulatorProfileConfig { mode: 'recommended' | 'custom' | 'disabled'; custom: EmulatorProfileOptions }
export interface EmulatorProfileStatus {
  version: number;
  source: string;
  host: { gpus: { vendor: string; device: string; driver: string }[]; displays: { name: string; width: number; height: number; refresh_hz: number; source: string }[]; session: string; notes: string[] };
  recommended: EmulatorProfileOptions;
  config: EmulatorProfileConfig;
  fields: { section: string; key: string; desired: string; current: string | null; managed: boolean; preserved: boolean }[];
  settings_path: string;
}

export interface EmulatorInfo {
  setup_build?: { system: string; title_id: string; ready: boolean } | null;
  firmware?: FirmwareStatus[];
  launch_presentation?: string;
  source_build?: boolean;
  source_receipt?: { commit: string; image: string; recipe: string; validation: string } | null;
  can_rollback?: boolean;
  id: string;
  name: string;
  systems: string[];
  /** True when library games launch through it; otherwise it can only be installed and opened. */
  integrated: boolean;
  upstream: string;
  requirement: string;
  installed_version: string | null;
  latest_version: string | null;
  status: 'not_installed' | 'ready' | 'update';
  program_dir: string | null;
  data_dir: string;
  bios_dir: string | null;
  icon: string | null;
  args: string[];
}

export interface BiosFile { system: string; file: string; region: string; version: string }
export interface EmulatorBuildStatus {
  state: 'running' | 'succeeded' | 'failed' | 'cancelled' | 'interrupted';
  phase: string;
  message: string;
  commit: string;
  log_path: string;
  log_tail: string;
}
export interface BiosImport { added: BiosFile[]; ignored: number }

export interface ManagerStatus { running: boolean; pid: number | null; stopping: boolean; protocol_version: number; snapshot_polling: boolean; event_replay: boolean; active_cancel: boolean }

export interface StreamingConnection { data_dir: string; socket: string }
export interface StreamingApp { id: string; title: string; support_hdr: boolean; start_virtual_compositor: boolean; start_audio_server: boolean }
export interface StreamingSession { session_id: string; app_id: string | null; client_ip: string; video_width: number; video_height: number; video_refresh_rate: number; audio_channel_count: number }
export interface RuntimeReceipt {
  image: string;
  built_at: string;
  wolf_revision: string;
  live_streaming_verified: boolean;
}
export interface RuntimeStatus {
  receipt: RuntimeReceipt | null;
  previous: RuntimeReceipt | null;
  building: boolean;
  job: 'build' | 'probe' | 'rollback' | null;
  error: { code: string; message: string } | null;
  probe: unknown;
  log: string;
}
export interface StreamingState {
  headless?: HeadlessStatus;
  connection: StreamingConnection;
  host: { apps: StreamingApp[]; clients: { client_id: string }[]; sessions: StreamingSession[] } | null;
  host_error: AppError | null;
  pending: { client_ip: string }[];
  viewer: { running: boolean; app_id?: string; connection_verified?: boolean };
  viewer_error: AppError | null;
  receiver_installed: boolean;
  receiver_error: AppError | null;
  operation: 'viewer' | 'install' | 'pair' | null;
  last_error: AppError | null;
}

export interface MusicTrack { id: string; title: string; file?: string | null; available: boolean; duration_seconds?: number | null }
export interface AudioDownload { running:boolean; album_id:string; title:string; message:string; added:number|null; error:AppError|null }
export interface MusicAlbum { id: string; title: string; artist: string; source_url: string; in_folder?: boolean; /** Its folder, from the library folder on. */ place?: string | null; cover?: string | null; cover_data_url?: string | null; cover_source?: string | null; drive?: string | null; game_keys?: string[]; tracks: MusicTrack[] }
export interface MusicDraft { game_key: string; album_id: string | null; title: string; artist: string; source_url: string }

export interface Ps3FirmwareStatus {
  job: {
    id: string; state: 'reviewed' | 'running' | 'promoting' | 'installed' | 'failed' | 'interrupted';
    message: string; review_token: string;
    package: {source: string; version: string; bytes: number; sha256: string};
    runner_version: string; program_sha256: string;
    output: {version: string; files: number; bytes: number; sha256: string} | null;
    exit_code: number | null; log_path: string | null;
  } | null;
  installed_version: string | null;
  managed_receipt: boolean;
}

export interface Ps3Inspection {
  source: string;
  source_kind: string;
  source_bytes: number | null;
  archive_unpacked_bytes: number | null;
  inspected_entries: number;
  truncated: boolean;
  playable: false;
  items: {
    path: string; kind: string; bytes: number | null;
    metadata: {title: string; title_id: string; category: string; app_version: string | null; system_version: string | null} | null;
    boot_file_present: boolean; artwork_present: boolean;
    status: string; next_action: string;
  }[];
  diagnostics: string[];
}

export interface MediaAsset { id:string; title:string; kind:'image'|'video'; bytes:number; source:string; spoiler:boolean; position:number; available:boolean; external_url?:string; }
export interface MediaCollection { id:string; title:string; game_keys:string[]; assets:MediaAsset[]; hidden_count?:number; }
export interface MediaDisc { path:string; source_bytes:number; signature:string; items:{path:string; bytes:number; kind:'image'|'video'; supported:boolean}[]; }
export interface AppListEntry { id:string; source:string; name:string; project:string|null; display_name:string; repository:string; provider:string; folder_name:string; release_asset_filter:string|null; tags:string[]; icon_url:string|null; recipe_id:string|null; status:'supported_recipe'|'needs_recipe'|'unsupported'; change:'add'|'already_present'|'update'; diagnostics:string[]; original:Record<string,unknown>; }
export interface AppListReview { token:string; source:string; sha256:string; diagnostics:string[]; entries:AppListEntry[]; }
export interface YoutubeSource { id:string; title:string; uploader:string; url:string; kind:'playlist'|'video'; duration:number|null; }
export interface YoutubePlaylist { title:string; uploader:string; url:string; tracks:YoutubeSource[]; truncated:boolean; }
export type FactField = 'year'|'genre'|'developer'|'publisher'|'players'|'description';
export interface MetadataCandidate {id:number;title:string;system?:string|null;facts?:Partial<GameInfo>|null;release_date?:string|null;country?:string|null;region?:string|null;country_id?:number|null;region_id?:number|null;}
export interface MetadataReview {token:string;provider:string;candidates:MetadataCandidate[];current?:GameInfo|null;}
export interface MetadataFactChange {id:string;}
export interface PackageExported { package:string; files:number; bytes:number; shared_bytes:number; }
export interface PackageImportReport { title:string; platform:string; files:number; bytes:number; creates:string[]; warnings:string[]; imported:boolean; }
export type PackageAction = 'export'|'inspect'|'import';
export interface PackageJobStatus { running:boolean; action:PackageAction|null; subject:string|null; error:{code:string;message:string}|null; result:PackageExported|PackageImportReport|null; }
export interface GameProton { proton:string; prefix:string; shared_with:number; builds:string[]; }
export interface WindowsStatus { watched:string[]; protons:string[]; }
export interface DownloadReport { windows:{name:string;program:string}[]; renpy:string[]; unclear:string[]; }
/** The build of the program that owns the library. */
export interface BuildInfo { commit: string; source_time: number; outdated: boolean; os: string; }
export interface LibraryApi {
  buildInfo(): Promise<BuildInfo>;
  uiPreferences(): Promise<Record<string, unknown> | null>;
  setUiPreferences(preferences: Record<string, unknown>): Promise<void>;
  windowsStatus(): Promise<WindowsStatus>;
  windowsGameProton(editionId: string): Promise<GameProton>;
  windowsSetGameProton(editionId: string, proton: string): Promise<GameProton>;
  windowsWatch(folder: string, on: boolean): Promise<string[]>;
  windowsCheckDownloads(): Promise<DownloadReport>;
  /** Adds the game in a folder, or lists it as not installed when only its installer is there. */
  windowsAddFolder(path: string): Promise<{ names: string[]; installed: boolean; known: boolean; drive: string | null }>;
  windowsAdd(exe: string, name: string, proton: string): Promise<string>;
  packageJobStatus(): Promise<PackageJobStatus>;
  packageJobStart(action: PackageAction, source: string, target?: string): Promise<void>;
  /** Pick one `.marquee` game package. */
  pickPackage(): Promise<string | null>;
  storageMoveStatus(): Promise<StorageMoveStatus>;
  storageMoveReview(parent: string): Promise<void>;
  storageMoveApply(id: string): Promise<void>;
  storageMoveRollback(id: string): Promise<void>;
  storageSnapshot(): Promise<StorageSnapshot>;
  saveSnapshots(): Promise<SaveSnapshot[]>;
  createSaveSnapshot(scope: string): Promise<SaveSnapshot | null>;
  restoreSaveSnapshot(scope: string, id: string): Promise<SaveSnapshot>;
  deleteSaveSnapshot(scope: string, id: string): Promise<void>;
  storageScan(): Promise<void>;
  storageSetFolder(kind: 'collection' | 'bios_inbox', path: string | null): Promise<void>;
  storageOpen(id: string): Promise<void>;
  previewAppList(source:string,json:string):Promise<AppListReview>;
  approveAppList(token:string,ids:string[]):Promise<number>;
  appListEntries():Promise<AppListEntry[]>;
  importPs3Disc(path:string):Promise<string>;
  searchGameMetadata(editionId:string,query:string):Promise<MetadataReview>;
  searchGameFacts(editionId:string,query:string):Promise<MetadataReview>;
  applyGameFacts(editionId:string,token:string,id:number):Promise<void>;
  applyGameFactFields(editionId:string,token:string,id:number,fields:FactField[]):Promise<MetadataFactChange>;
  gameFactChange(editionId:string):Promise<MetadataFactChange|null>;
  undoGameFactChange(editionId:string,changeId:string):Promise<void>;
  applyMetadataMatch(editionId:string,token:string,candidateId:number):Promise<void>;

  mediaCollections(gameKey?:string):Promise<MediaCollection[]>;
  mediaCreate(title:string,gameKey?:string):Promise<string>;
  mediaLinkVideo(collectionId:string,title:string,url:string):Promise<void>;
  mediaOpenLink(id:string):Promise<void>;
  mediaLink(id:string,gameKey:string,linked:boolean):Promise<void>;
  mediaImport(id:string,paths:string[]):Promise<void>;
  mediaInspectDisc(path:string):Promise<MediaDisc>;
  mediaImportDisc(id:string,path:string,signature:string,member:string):Promise<void>;
  mediaPosition(id:string,position:number):Promise<void>;
  mediaUpdate(id:string,title:string,spoiler:boolean):Promise<void>;
  mediaRemove(id:string):Promise<void>;
  mediaRestoreHidden(id:string):Promise<void>;
  mediaUrl(id:string):Promise<string>;
  videos(): Promise<VideoLibrary>;
  videosScan(): Promise<FilmScan>;
  videosAddFolder(path: string): Promise<FilmScan>;
  /** The folder was moved or renamed; names, albums and progress stay. */
  videosMoveFolder(path: string, to: string): Promise<FilmScan>;
  /** Another name in Marquee; an empty one brings back the file's own. */
  videosRename(id: string, title: string): Promise<void>;
  /** Makes an own album, or renames the one with this id. */
  videosSaveAlbum(title: string, albumId?: string): Promise<string>;
  videosDeleteAlbum(albumId: string): Promise<void>;
  /** What an own album holds, in this order. */
  videosSetAlbum(albumId: string, ids: string[]): Promise<void>;
  films():Promise<FilmLibrary>;
  filmsAddFolder(path:string):Promise<FilmScan>;
  filmsRemoveFolder(path:string):Promise<void>;
  filmsScan():Promise<FilmScan>;
  filmTracks(id:string):Promise<FilmTracks>;
  filmSpeech(id:string,after:number):Promise<FilmSpeech>;
  filmSpeechStart(id:string,sound:number|null):Promise<void>;
  filmSpeechStop():Promise<void>;
  devices():Promise<PairedDevices>;
  devicesTurn(on:boolean):Promise<PairedDevices>;
  /** Shows a code that pairs one device. */
  devicesCode():Promise<PairedDevices>;
  devicesCodeCancel():Promise<PairedDevices>;
  devicesRemove(id:string):Promise<PairedDevices>;
  computers():Promise<PairedComputers>;
  /** The games of the owner's other computers, matched with the ones here. */
  computersLibrary():Promise<SharedLibrary>;
  computersMedia():Promise<SharedMedia>;
  /** Shows a code that pairs one computer. */
  computersCode():Promise<PairedComputers>;
  computersCodeCancel():Promise<PairedComputers>;
  computersFind():Promise<FoundComputer[]>;
  computersLook(address:string):Promise<ComputerLook>;
  computersPair(address:string,fingerprint:string,code:string):Promise<PairedComputers>;
  computersRemove(id:string):Promise<PairedComputers>;
  computersSame(id:string,other:string|null):Promise<PairedComputers>;
  computersLink(a:GamePlace,b:GamePlace):Promise<void>;
  computersUnlink(copy:GamePlace):Promise<void>;
  /** Looks up the next few posters and descriptions; resolves to how many titles are left. */
  filmsLookup():Promise<number>;
  filmsPopular():Promise<FilmInfo[]>;
  filmsPosition(id:string,position:number):Promise<void>;
  filmsWatched(id:string,watched:boolean):Promise<void>;
  filmUrl(id:string):Promise<string>;
  pickMedia(kind?:'image'|'video'):Promise<string[]>;
  pickMediaDisc():Promise<string|null>;

  musicSearchYoutube(query:string,kind:'playlist'|'video'):Promise<YoutubeSource[]>;
  musicInspectYoutube(url:string):Promise<YoutubePlaylist>;
  musicOpenYoutube(url:string):Promise<void>;
  musicLinkYoutube(gameKey:string,url:string,title:string):Promise<string>;
  musicAudioStatus():Promise<AudioDownload>;
  musicAudioStart(albumId:string,url:string,title:string):Promise<void>;
  musicAudioCancel():Promise<void>;
  musicAlbums(gameKey?: string): Promise<MusicAlbum[]>;
  musicFolders(): Promise<string[]>;
  musicAddFolder(path: string): Promise<MusicScan>;
  musicRemoveFolder(path: string): Promise<void>;
  musicMoveFolder(path: string, to: string): Promise<MusicScan>;
  musicScan(): Promise<MusicScan>;
  musicFind(title: string): Promise<void>;
  musicOpenSource(albumId: string): Promise<void>;
  musicSaveAlbum(draft: MusicDraft): Promise<string>;
  musicLink(gameKey: string, albumId: string, linked: boolean): Promise<void>;
  musicImport(albumId: string, paths: string[]): Promise<number>;
  musicRemoveTrack(albumId: string, trackId: string): Promise<void>;
  musicAddSongs(albumId: string, trackIds: string[]): Promise<number>;
  musicOrder(albumId: string, trackIds: string[]): Promise<void>;
  musicRenameTrack(albumId: string, trackId: string, title: string): Promise<void>;
  musicDeleteAlbum(albumId: string): Promise<void>;
  musicUrl(trackId: string): Promise<string>;
  /** Desktop only: closing the window keeps music that is playing. */
  musicPlaying?(playing: boolean): Promise<void>;
  pickMusic(): Promise<string[]>;
  pickMusicCover(): Promise<string | null>;
  musicSetCover(albumId: string, path: string | null): Promise<void>;
  headlessStatus(editionId?: string): Promise<HeadlessStatus>;
  headlessLaunch(editionId: string): Promise<void>;
  headlessStop(): Promise<void>;
  streamingState(): Promise<StreamingState>;
  streamingSaveConnection(connection: StreamingConnection): Promise<void>;
  streamingOpenViewer(appId: string): Promise<void>;
  streamingPairViewer(): Promise<void>;
  streamingInstallViewer(): Promise<void>;
  streamingDisconnectViewer(): Promise<unknown>;
  streamingPair(clientIp: string, pin: string): Promise<void>;
  streamingRevoke(clientId: string): Promise<void>;
  streamingEndGame(sessionId: string): Promise<void>;
  streamingRuntimeStatus(): Promise<RuntimeStatus>;
  streamingRuntimeBuild(): Promise<void>;
  streamingRuntimeCancel(): Promise<void>;
  streamingRuntimeProbe(nvidia?: boolean): Promise<unknown>;
  streamingRuntimeRollback(): Promise<unknown>;
  torrentDownloads(): Promise<TorrentDownload[]>;
  inspectTorrentPreparation(infoHash: string, path: string, system: string): Promise<PreparationJob>;
  browserJobs(): Promise<BrowserJob[]>;
  inspectBrowserPreparation(id: string, system: string): Promise<PreparationJob>;
  cancelBrowserJob(id: string): Promise<BrowserJob>;
  managerStatus(): Promise<ManagerStatus>;
  startManager(): Promise<ManagerStatus>;
  stopManager(): Promise<ManagerStatus>;
  preparationSystems(): Promise<{ id: string; name: string }[]>;
  preparationJobs(): Promise<PreparationJob[]>;
  inspectPreparation(path: string, system: string): Promise<PreparationJob>;
  startPreparation(id: string, reviewToken: string): Promise<PreparationJob>;
  cancelPreparation(id: string): Promise<PreparationJob>;
  /** Says what a file or folder is without changing anything. */
  identifyAdd(path: string): Promise<AddPlan[]>;
  /** Adds one file or game folder. Does not rescan: rescan after the batch. */
  addPath(path: string, options: AddOptions): Promise<AddReport>;
  pickGameFiles(): Promise<string[]>;
  editionSetup(editionId: string): Promise<GameSetup>;
  startSetup(system: string, titleId: string): Promise<SetupStatus>;
  setupStatus(): Promise<SetupStatus>;
  pickArchives(): Promise<string[]>;
  pickConsoleContent(): Promise<string | null>;
  inspectConsole(path:string, system: 'ps4'|'ps5'|'xbox'|'xbox360'): Promise<ConsoleInspection>;
  pickPs3Content(): Promise<string | null>;
  pickPs3Firmware(): Promise<string | null>;
  pickPortRom(): Promise<string | null>;
  ps3FirmwareStatus(): Promise<Ps3FirmwareStatus>;
  reviewPs3Firmware(path: string): Promise<Ps3FirmwareStatus>;
  installPs3Firmware(reviewToken: string): Promise<Ps3FirmwareStatus>;
  inspectPs3(path: string): Promise<Ps3Inspection>;
  pickTorrent(): Promise<string | null>;
  onFileDrop(handler: (paths: string[]) => void): Promise<() => void>;
  emulatorProfile(id: string): Promise<EmulatorProfileStatus>;
  configureEmulatorProfile(id: string, config: EmulatorProfileConfig): Promise<EmulatorProfileStatus>;
  importCatalogue(snapshot: unknown): Promise<CatalogueSnapshot>;
  linkCatalogue(editionId: string, recordId: string, mediaId: string): Promise<void>;
  unlinkCatalogue(editionId: string): Promise<void>;
  matchCatalogue(editionId: string): Promise<CatalogueLink>;
  clearCatalogue(): Promise<void>;
  openCataloguePage(recordId: string): Promise<void>;
  /** `desktop` = native window, `web` = browser attached to a running Marquee. */
  kind: 'desktop' | 'web';
  snapshot(): Promise<LibrarySnapshot>;
  addRoot(path: string, system?: string): Promise<LibraryRoot>;
  pickRoot(title?: string): Promise<string | null>;
  scan(rootId?: string): Promise<ScanReport>;
  listRunners(): Promise<Runner[]>;
  selectRunner(id: string): Promise<void>;
  selectSystemRunner(system: string, id: string): Promise<void>;
  setGameRunner(editionId: string, id: string | null): Promise<void>;
  setGameVersion(editionId: string, version: string): Promise<void>;
  setDisplayMode(mode: 'window' | 'fullscreen'): Promise<void>;
  setTorrentSettings(settings: TorrentSettings): Promise<void>;
  transferStatus(): Promise<TransferStatus>;
  transferShare(editionId: string): Promise<void>;
  transferShareFilm(id: string): Promise<void>;
  transferGet(link: string): Promise<void>;
  transferReview(path: string): Promise<TorrentReview>;
  transferAddFile(path: string, reviewToken: string, peers?: string[]): Promise<void>;
  transferPause(infoHash: string): Promise<void>;
  transferResume(infoHash: string): Promise<void>;
  transferStop(infoHash: string): Promise<void>;
  launch(editionId: string): Promise<Session>;
  setFavourite(editionId: string, favorite: boolean): Promise<void>;
  setDisplayTitle(editionId: string, title: string): Promise<void>;
  /** A game without files: Play stays disabled until a matching file is scanned. Returns its edition id. */
  addWantedGame(system: string, title: string, status: 'wishlist' | 'owned'): Promise<string>;
  setWantedStatus(editionId: string, status: 'wishlist' | 'owned'): Promise<void>;
  removeWantedGame(editionId: string): Promise<void>;
  subscribe(handler: (event: CoreEvent) => void): () => void;
  whenReady(): Promise<void>;
  /** Address that opens this same library in a browser (desktop only). */
  webUrl(): Promise<string | null>;
  /** Native action: lazily enable browser access and open its authenticated address. */
  openWeb(): Promise<void>;
  installPcsx2(channel?: string): Promise<Runner[]>;
  refreshArtwork(editionId?: string): Promise<ArtworkReport>;
  listKeys(): Promise<KeyInfo[]>;
  setKey(id: string, value: string): Promise<KeyInfo[]>;
  clearKey(id: string): Promise<KeyInfo[]>;
  lutrisLibrary(): Promise<LutrisSnapshot>;
  configureLutris(config: LutrisConfig): Promise<LutrisSnapshot>;
  openLutrisGame(id: string): Promise<void>;
  listLaunchers(): Promise<LauncherInfo[]>;
  saveLauncher(launcher: LauncherConfig): Promise<LauncherInfo[]>;
  removeLauncher(id: string): Promise<LauncherInfo[]>;
  openLauncher(id: string): Promise<void>;
  purpleStatus(): Promise<PurpleStatus>;
  installPurple(): Promise<PurpleStatus>;
  cancelPurple(): Promise<PurpleStatus>;
  openPurple(): Promise<void>;
  pickExecutable(): Promise<string | null>;
  gameSessions(editionId: string): Promise<GameHistory>;
  playSummary(): Promise<PlaySummary>;
  xeniaSaves(editionId: string): Promise<XeniaSaves>;
  listPorts(): Promise<PortInfo[]>;
  checkPortUpdates(): Promise<PortInfo[]>;
  installPort(portId: string): Promise<PortInfo[]>;
  setupPort(portId: string, path: string): Promise<PortInfo[]>;
  cancelPortInstall(portId: string): Promise<PortInfo[]>;
  launchPort(portId: string): Promise<void>;
  /** Close the running local game or port; `force` kills it at once. */
  stopGame(force: boolean): Promise<void>;
  portSessions(portId: string): Promise<GameHistory>;
  openPortFolder(portId: string): Promise<void>;
  listEmulators(): Promise<EmulatorInfo[]>;
  checkEmulatorUpdates(): Promise<EmulatorInfo[]>;
  installEmulator(id: string): Promise<EmulatorInfo[]>;
  buildEmulator(id: string): Promise<void>;
  emulatorBuildStatus(id: string): Promise<EmulatorBuildStatus | null>;
  cancelEmulatorBuild(id: string): Promise<void>;
  rollbackEmulator(id: string): Promise<EmulatorInfo[]>;
  uninstallEmulator(id: string, purgeData: boolean): Promise<EmulatorInfo[]>;
  openEmulator(id: string): Promise<void>;
  configureEmulator(id: string, args: string[]): Promise<EmulatorInfo[]>;
  listBios(): Promise<BiosFile[]>;
  importBios(path: string): Promise<BiosImport>;
  removeBios(system: string): Promise<number>;
}

export interface BrowserJob {
  job_id: string;
  selection: { provider: string; title: string; source_url: string; link_type?: string };
  state: 'waiting' | 'downloading' | 'completed' | 'interrupted' | 'cancelled';
  bytes: number;
  total: number | null;
  cancel_requested: boolean;
  error: string | null;
  result: { filename: string; bytes: number; sha256: string; content_verified: boolean } | null;
  preparation_id?: string;
  source_available?: boolean;
}

export interface ArtworkReport {
  media_added?: number;
  info_updated?: number;
  fetched: number;
  skipped: number;
  failed: number;
}

export interface CatalogueVariant {
  regions?: string[]; languages?: string[]; verified_at?: string | null;
  media_id: string; filename: string; version: string; size: string; serial: string;
  crc32: string; md5: string; sha1: string;
  download_url?: string;
}
export interface CatalogueRecord {
  provenance?: Record<string, { source_url: string; exported_at: string; imported_at: string; method: string }>;
  id: string; game_id: string; system: string; title: string; regions: string; languages: string;
  version: string; rating: string; url: string; has_detail: boolean; media: CatalogueVariant[];
  players: number | null; year: number | null;
  ratings: { graphics: number | null; sound: number | null; gameplay: number | null; overall: number | null };
  rating_votes: number | null; verified_at: string | null;
  cover: { data_url: string; credit: string; source_url: string } | null;
  exported_at: string; imported_at: string;
}
export interface CatalogueLink { edition_id: string; record_id: string; media_id: string; method: string; valid: boolean }
export interface CatalogueSnapshot {
  records: CatalogueRecord[];
  systems: { slug: string; name: string; category: string; launch_year: string; url: string }[];
  links: CatalogueLink[];
}

export interface ConsoleInspection {
 xbox360?: {title_id:string;media_id:string;version:number;disc_number:number;disc_count:number}|null;
 source: string; system: string; kind: string; bytes: number; content_id: string|null; content_type:number|null; content_flags:number|null;
 metadata: {title:string;title_id:string;category:string;app_version:string|null}|null;
 role:string; archive: {entries:number;files:number;unpacked_bytes:number;candidates:{path:string;bytes:number;role:string}[];sample:string[];truncated:boolean}|null;
 diagnostics:string[];playable:boolean;
}

export interface Film {
  id: string; title: string; year: number | null; season: number | null; episode: number | null;
  duration: number; width: number; height: number; hdr: boolean; position: number; watched: boolean; added: number;
  available: boolean; direct: boolean; can_enhance: boolean; info_key: string; drive: string | null;
}
/** A video from the owner's folders. `file` is its file's name, `title` what it is called here. */
export interface OwnVideo extends Film { file: string; bytes: number }
export interface VideoAlbum { id: string; title: string; in_folder: boolean; place?: string | null; videos: string[] }
export interface VideoLibrary { folders: string[]; videos: OwnVideo[]; albums: VideoAlbum[] }
export interface FilmInfo { imdb: string; series: boolean; title: string; year: number | null; description: string; genres: string[]; cast: string[]; rating: string; trailer: string | null; poster: string | null; episodes: Record<string, string> }
/** `picture`: subtitles that are drawn into the film while it converts. */
export interface FilmTrack { id: number; language: string; title: string; picture: boolean }
export interface FilmTracks { audio: FilmTrack[]; subtitles: FilmTrack[] }
export interface FilmCue { start: number; end: number; text: string }
/** Subtitles written from a film's speech. `reached` is the second written up to. */
export interface SharedComputer {
  id: string; name: string; os: string; online: boolean; seen_at: number;
  /** The other system of the same computer. */
  same_as: string | null;
  /** The pairing was ended on the other side. */
  ended: boolean; games: number;
}
export interface PairedComputers {
  on: boolean; error: string; address: string; check: string;
  code: string | null; code_seconds: number; name: string; os: string; computers: SharedComputer[];
}
export interface FoundComputer { name: string; address: string }
export interface ComputerLook { name: string; address: string; fingerprint: string; check: string }
/** A game on one computer; `computer` is empty for this one. */
export interface GamePlace { computer: string; game: string }
export interface SharedCopy { computer: string; game: string; title: string; bytes: number; linked: boolean; drive: string | null; away: boolean; installer: boolean }
export interface SharedGame {
  id: string; local: string[]; copies: SharedCopy[]; cover_path: string | null;
  system: string; title: string; serial: string | null; region: string | null; bytes: number; discs: number;
  year: number | null; genre: string | null; developer: string | null; publisher: string | null; players: number | null; description: string | null;
}
export interface SharedLibrary { name: string; os: string; computers: SharedComputer[]; games: SharedGame[]; linked: string[]; drives: Record<string, string> }
/** `away`: its disk is not connected there. `here`: this library has it too. */
interface ElsewhereMedia { computer: string; here: boolean; place: string | null; away: boolean; title: string; seconds: number }
export interface ElsewhereFilm extends ElsewhereMedia { year: number | null; season: number | null; episode: number | null; height: number; bytes: number }
export interface ElsewhereAlbum extends ElsewhereMedia { artist: string; songs: number }
export interface SharedMedia { computers: SharedComputer[]; films: ElsewhereFilm[]; albums: ElsewhereAlbum[] }
/** The owner's TV and phones that may play from this library. */
export interface PairedDevices {
  on: boolean; error: string; address: string; check: string;
  code: string | null; code_seconds: number;
  devices: { id: string; name: string; paired_at: number; seen_at: number }[];
}
export interface FilmSpeech { available: boolean; running: boolean; busy: boolean; message: string; error: string; reached: number; sound: number | null; total: number; cues: FilmCue[] }
export interface FilmLibrary { folders: string[]; films: Film[]; info: Record<string, FilmInfo> }
export interface MusicScan { albums: number; added: number; updated: number; unreadable: number }
export interface FilmScan { added: number; updated: number; unreadable: number }
