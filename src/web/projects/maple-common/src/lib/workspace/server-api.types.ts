/** Axis-aligned bounding box. Coordinate space is set by the producer
 * and documented at the use site — face bboxes are normalised `[0,1]`
 * proportions of the source image (used as CSS percentages by the crop
 * helper). Consumers must respect the documented units. */
export interface Bbox {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface ApiPlaceAddress {
  house_number?: string;
  road?: string;
  neighbourhood?: string;
  suburb?: string;
  city?: string;
  town?: string;
  village?: string;
  county?: string;
  state?: string;
  state_code?: string;
  postcode?: string;
  country?: string;
  country_code?: string;
}

export interface ApiPlacePoi {
  name: string;
  category: string;
  type: string;
}

export interface ApiPlaceRollups {
  locality: string | null;
  region: string | null;
  country_code: string | null;
}

export interface ApiPlace {
  source: string;
  geocoder_version: number;
  geocoded_at: string;
  lat: number;
  lon: number;
  display_name: string | null;
  address: ApiPlaceAddress;
  pois: ApiPlacePoi[];
  rollups: ApiPlaceRollups;
  search_blob: string;
}

export interface ApiAssetFace {
  bbox: Bbox;
  person_id: string | null;
  confidence: number;
}

export interface ApiEnrichmentStageState {
  done_at: string | null;
  locked_by: string | null;
  lease_expires_at: string | null;
  attempts: number;
  last_error: string | null;
  version: number | null;
  dead_letter_at: string | null;
}

export type ApiEnrichmentStage = 'geocode' | 'face' | 'describe';

export interface ApiEnrichment {
  geocode: ApiEnrichmentStageState;
  face: ApiEnrichmentStageState;
  describe: ApiEnrichmentStageState;
}

export interface ApiOcrMeta {
  /** The describe stage is the sole writer and stamps `'qwen2.5-vl'`. The
   * `'tesseract'` literal remains because pre-#158 installs still have
   * rows tagged that way until the describe stage re-runs them — the API
   * returns the value verbatim (no read-side rewrite). */
  engine: 'qwen2.5-vl' | 'tesseract';
  engine_version: string;
  generated_at: string;
  /** `null` for the qwen2.5-vl path. Legacy Tesseract rows carry the
   * engine's reported 0-100 mean confidence. */
  mean_confidence?: number | null;
}

export interface ApiDescriptionMeta {
  provider?: string;
  model?: string;
  cost_usd?: number;
  generated_at?: string;
  prompt_version?: number;
  [key: string]: unknown;
}

/**
 * Structured vision metadata from the describe stage.
 * Mirrors `VisionDoc` in `src/api/src/db/schema.ts`. `null` until the
 * stage has run on the asset.
 *
 * Prompt v7 classifies `is_screenshot` first and nulls every scene field
 * below when it's true (screenshot short-circuit) — that's why
 * `scene_type` / `time_of_day` / `lighting` / `weather` / `framing` /
 * `shot_type` are nullable here.
 */
export interface ApiVision {
  caption: string;
  /** Flat search keywords (prompt v7). `undefined` on rows captioned
   * before v7, which is why readers must guard before iterating. */
  tags?: string[];
  subjects: string[];
  scene_type: 'indoor' | 'outdoor' | 'aerial' | 'macro' | 'studio' | 'mixed' | null;
  setting: string | null;
  activity: string | null;
  time_of_day:
    | 'morning'
    | 'midday'
    | 'afternoon'
    | 'golden hour'
    | 'evening'
    | 'night'
    | 'unknown'
    | null;
  lighting:
    | 'natural'
    | 'artificial'
    | 'mixed'
    | 'low-light'
    | 'backlit'
    | 'flash'
    | 'unknown'
    | null;
  weather: 'clear' | 'cloudy' | 'rainy' | 'snowy' | 'foggy' | 'indoor' | 'unknown' | null;
  mood: string;
  colors: string[];
  /** Shot tightness (prompt v7). Replaced `composition`, which mixed
   * tightness with orientation and vantage. */
  framing?: 'wide' | 'medium' | 'close-up' | 'macro' | null;
  /** @deprecated Superseded by `framing` in prompt v7; still present on
   * rows captioned before the v7 re-run. */
  composition?: 'wide shot' | 'close-up' | 'portrait' | 'landscape' | 'aerial' | 'macro' | null;
  text_visible: string | null;
  notable_objects: string[];
  shot_type: 'action' | 'static' | 'candid' | 'posed' | 'architectural' | 'nature' | 'event' | null;
  /** True when the image is a screenshot rather than a photograph. */
  is_screenshot: boolean;
  /** People visible in the frame (prompt v7), partially-visible included.
   * Always 0 on screenshots. `undefined` on rows captioned before v7 —
   * distinct from a genuine 0, so the info pane must not render it. */
  people_count?: number;
  /** Nudity classification ladder (prompt v5): `'explicit'` auto-hides the
   * asset, `'suggestive'` does not, `'none'` is the common case. */
  nudity: 'none' | 'suggestive' | 'explicit';
  /** @deprecated Superseded by `nudity` in prompt v5. Rows written under
   * `prompt_version` <= 4 carry this instead; readers must handle both
   * until every row has been re-captioned (targetVersion 6). */
  nudity_detected?: boolean;
  /** @deprecated Dropped in prompt v5 — derivable from `scene_type`. Rows
   * written under `prompt_version` <= 4 carry this; readers must handle
   * its absence. */
  indoor_outdoor?: 'indoor' | 'outdoor';
}

export interface ApiVisionMeta {
  provider: 'ollama' | 'anthropic' | 'openai' | 'gemini';
  model: string;
  prompt_version: number;
  generated_at: string;
  raw_response_size: number;
}

/**
 * Display projection of the transcribe stage's `TranscriptDoc`
 * (`src/api/src/db/schema.ts`). `null` until the stage has run, or when
 * the asset carries no audio track. The per-segment timing array is
 * omitted server-side — the info pane renders `text` as one block.
 */
export interface ApiTranscript {
  text: string;
  language: string;
  model: string;
  duration_sec: number | null;
  generated_at: string;
}

export interface ApiAssetDetail {
  id: string;
  folder_id: string;
  filename: string;
  abs_path: string;
  size: number;
  mtime: number;
  rating: number;
  flag: -1 | 0 | 1;
  color_label: string;
  indexed_at: string;
  place: ApiPlace | null;
  faces: ApiAssetFace[];
  description: string | null;
  description_meta: ApiDescriptionMeta | null;
  ocr_text: string | null;
  ocr_meta: ApiOcrMeta | null;
  /** Structured vision data from the describe stage. */
  vision: ApiVision | null;
  vision_meta: ApiVisionMeta | null;
  /** Speech-to-text from the transcribe stage (video/audio assets).
   * `null` for images and un-transcribed assets. */
  transcript: ApiTranscript | null;
  /** Top-level mirror of `vision.is_screenshot` — seeded by the exif
   * stage heuristic, overwritten by the describe stage's VLM verdict.
   * `null` for legacy rows indexed before #175. */
  is_screenshot: boolean | null;
  hidden?: boolean;
  hidden_reason?: 'manual' | 'nudity' | 'nudity-burst' | 'folder' | null;
  hidden_ack?: boolean;
  enrichment: ApiEnrichment;
  /** Per-destination mirror state, projected from Maple's SQLite backup tables. */
  mirrors?: ApiAssetMirrorState[];
}

export interface ApiAssetMirrorState {
  destinationId: string;
  destinationName: string;
  provider: 'folder' | 'google-drive';
  enabled: boolean;
  path: string;
  state: 'active' | 'trash' | 'purged';
  status: 'synced' | 'pending' | 'error' | 'paused' | 'trash' | 'purged';
  sequence: number;
  verifiedSequence: number;
  attempts: number;
  retryAt: number;
  lastError: string | null;
}

export interface ApiDirEntry {
  name: string;
  path: string;
  hasChildren: boolean;
}

export interface ApiDirListing {
  path: string;
  parent: string | null;
  entries: ApiDirEntry[];
}
