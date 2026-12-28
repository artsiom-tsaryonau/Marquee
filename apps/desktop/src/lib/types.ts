// Mirrors the unified game entry in docs/ROADMAP.md (Architecture → Unified game entry).

export type Source = 'steam' | 'gog' | 'epic' | 'lutris' | 'port' | 'rom' | 'catalogue' | 'computer';

export type Platform =
  | 'unknown'
  | 'pc-linux'
  | 'pc-windows'
  | 'windows' | 'renpy' | 'vita'
  | 'nes'
  | 'snes'
  | 'n64'
  | 'gamecube'
  | 'ps1'
  | 'ps2'
  | 'gba'
  | 'neogeo' | 'genesis' | 'atari2600' | 'atari5200' | 'sms' | 'atari7800' | 'tg16' | 'tgcd' | 'cdi'
  | 'segacd' | 'jaguar' | '32x' | 'saturn' | 'jaguarcd' | 'dreamcast' | 'xbox' | 'xbox360'
  | 'xbox360-digital' | 'ps3' | 'ps4' | 'ps5' | 'wii' | 'wiiware' | 'wiiu' | 'gb' | 'lynx' | 'gamegear'
  | 'virtualboy' | 'gbc' | 'ds' | 'psp' | '3ds' | 'switch';

export type Motif = 'sun' | 'rings' | 'peaks' | 'grid' | 'waves' | 'shards' | 'orbit' | 'monolith';

/** Procedural artwork parameters; stand-in for downloaded cover/hero/logo images. */
export interface Art {
  hue: number;
  hue2: number;
  motif: Motif;
  /** Logo lettering style. */
  logo: 'wide' | 'serif' | 'mono' | 'heavy';
}

export type SetupState = 'runner_missing' | 'missing' | 'unverified' | 'launch_tested';

export interface GameEntry {
  launchPending?: string;
  runnerOverride?: string;
  versions?: import('./api/contracts').GameVersions;
  metadata?: import('./api/contracts').CatalogueRecord;
  metadataMediaId?: string;
  metadataMatch?: string;
  /** Backend raw-ISO matcher capability for this concrete media file. */
  catalogueMatchSupported?: boolean;
  languages?: string[];
  revision?: string;
  players?: number;
  /** A game added without files; Play is disabled until a matching file is scanned. */
  wanted?: 'wishlist' | 'owned';
  /** Not installed: where its installer is kept. */
  installer?: string;
  developer?: string;
  publisher?: string;
  /** Plain text, from TheGamesDB. */
  description?: string;
  descriptionSource?: string;
  id: string;
  /** Explicit catalogue identity, independent of a concrete installation ID. */
  canonicalId?: string;
  editionKey?: string;
  editionLabel?: string;
  /** More than one for a multi-disc game shown as one entry. */
  discCount?: number;
  launchMethod?: import('./unified').LaunchMethod;
  heroUrl?: string;
  screenshots?: { url: string; caption: string }[];
  mediaCredit?: string;
  mediaSource?: string;
  title: string;
  tagline: string;
  platform: Platform;
  source: Source;
  installed: boolean;
  /** Only other computers have it: which, and whether one of them is on. */
  elsewhere?: { label: string; online: boolean };
  genre: string;
  year: number;
  playtimeMin: number;
  lastPlayed: string | null;
  addedAt: string;
  favorite: boolean;
  serial?: string;
  region?: string;
  mediaMissing?: boolean;
  rootOffline?: boolean;
  setupState?: SetupState;
  runnerId?: string;
  runnerName?: string;
  mediaIssue?: string;
  ratings: Ratings;
  /** Hours: main story, main + extras, completionist (IGDB). */
  timeToBeat: [number, number, number] | null;
  achievements: { unlocked: number; total: number } | null;
  /** Steam games: PICS app info + Web API (see roadmap, "Steam data the way SteamDB gets it"). */
  steam?: SteamInfo;
  lutris?: { service: string; storeId: string | null; runner: string | null };
  /** Ports only: requirement state shown on the card. */
  portStatus?: PortStatus;
  art: Art;
  /** convertFileSrc URL for a cached cover, if one was fetched. */
  coverUrl?: string;
  /** A small copy of a large cover, for lists. */
  coverSmallUrl?: string;
}

export interface SteamInfo {
  playersNow: number;
  updatedDaysAgo: number;
  patchTitle: string;
  deck: 'verified' | 'playable' | 'unsupported' | 'unknown';
}

/** 0–100 per source; null when that site has no score. */
export interface Ratings {
  critic: number | null;
  criticCount: number;
  user: number | null;
  steamReviews: { percent: number; count: number } | null;
}

export type PortStatus = 'installed' | 'ready' | 'needs-rom' | 'needs-data' | 'update' | 'review' | 'not-installed';

export interface PortEntry {
  job?: { state: string; message: string; error_code: string | null } | null;
  id: string;
  name: string;
  game: string;
  family: string;
  platform: Platform;
  upstream: string;
  version: string;
  installedVersion?: string | null;
  latestVersion?: string | null;
  playtimeSeconds?: number;
  lastPlayed?: string | null;
  status: PortStatus;
  requirement: string;
  art: Art;
}

