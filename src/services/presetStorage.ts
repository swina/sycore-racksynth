import { ModMatrix, SynthParameters, SynthPatch } from '../types/synth';
import { DEFAULT_INIT_PARAMS, DEFAULT_MOD_MATRIX, INITIAL_PATCHES, PATCH_CATEGORIES } from '../data/synthPresets';

const STORAGE_KEY = 'racksynth_user_presets_v2';
const FACTORY_OVERRIDES_KEY = 'racksynth_factory_overrides_v1';

function normalizeModMatrix(
  raw: Partial<ModMatrix> | undefined,
  lfoTarget: SynthParameters['lfoTarget'],
  lfoDepth: number
): ModMatrix {
  const defaultLfoDest =
    lfoTarget === 'mix' ? 'oscMix' : lfoTarget;
  return {
    pitchWheel: {
      dest: raw?.pitchWheel?.dest ?? DEFAULT_MOD_MATRIX.pitchWheel.dest,
      amount: typeof raw?.pitchWheel?.amount === 'number' ? raw.pitchWheel.amount : DEFAULT_MOD_MATRIX.pitchWheel.amount,
    },
    modWheel: {
      dest: raw?.modWheel?.dest ?? DEFAULT_MOD_MATRIX.modWheel.dest,
      amount: typeof raw?.modWheel?.amount === 'number' ? raw.modWheel.amount : DEFAULT_MOD_MATRIX.modWheel.amount,
    },
    lfo: {
      dest: raw?.lfo?.dest ?? defaultLfoDest,
      amount: typeof raw?.lfo?.amount === 'number' ? raw.lfo.amount : Math.round(lfoDepth),
    },
    adsr: {
      dest: raw?.adsr?.dest ?? DEFAULT_MOD_MATRIX.adsr.dest,
      amount: typeof raw?.adsr?.amount === 'number' ? raw.adsr.amount : DEFAULT_MOD_MATRIX.adsr.amount,
    },
  };
}

/**
 * Normalizes any partial or legacy preset parameter payload against defaults
 * so imported or older patches always load safely.
 */
export function normalizeParams(raw: Partial<SynthParameters> | undefined): SynthParameters {
  const src = raw || {};
  const merged = {
    ...DEFAULT_INIT_PARAMS,
    ...src,
  };
  return {
    ...merged,
    switch2: false,
    modMatrix: normalizeModMatrix(src.modMatrix, merged.lfoTarget, merged.lfoDepth),
  };
}

export function loadUserPresets(): SynthPatch[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((item): item is SynthPatch => Boolean(item && typeof item.id === 'string' && typeof item.name === 'string'))
      .map((item, idx) => ({
        ...item,
        isUser: true,
        number: `U${String(idx + 1).padStart(2, '0')}`,
        category: PATCH_CATEGORIES.includes(item.category) ? item.category : 'DRONE',
        author: item.author || 'USER',
        description: item.description || 'Custom user atmospheric preset.',
        params: normalizeParams(item.params),
      }));
  } catch {
    return [];
  }
}

export function saveUserPresets(userPresets: SynthPatch[]): SynthPatch[] {
  const renumbered = userPresets.map((p, idx) => ({
    ...p,
    isUser: true,
    number: `U${String(idx + 1).padStart(2, '0')}`,
    params: normalizeParams(p.params),
  }));
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(renumbered));
  } catch {
    // Ignore storage quota issues
  }
  return renumbered;
}

interface FactoryOverrideRecord {
  name: string;
  category: SynthPatch['category'];
  author: string;
  description: string;
  params: SynthParameters;
  updatedAt?: number;
}

function loadFactoryOverridesMap(): Record<string, FactoryOverrideRecord> {
  try {
    const raw = localStorage.getItem(FACTORY_OVERRIDES_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return {};
    return parsed as Record<string, FactoryOverrideRecord>;
  } catch {
    return {};
  }
}

function saveFactoryOverridesMap(map: Record<string, FactoryOverrideRecord>) {
  try {
    localStorage.setItem(FACTORY_OVERRIDES_KEY, JSON.stringify(map));
  } catch {
    // Ignore storage quota issues
  }
}

export function loadFactoryPatches(): SynthPatch[] {
  const overrides = loadFactoryOverridesMap();
  return INITIAL_PATCHES.map((base) => {
    const ov = overrides[base.id];
    if (!ov) return base;
    return {
      ...base,
      name: typeof ov.name === 'string' && ov.name.trim() ? ov.name : base.name,
      category: PATCH_CATEGORIES.includes(ov.category) ? ov.category : base.category,
      author: typeof ov.author === 'string' && ov.author.trim() ? ov.author : base.author,
      description:
        typeof ov.description === 'string' && ov.description.trim()
          ? ov.description
          : base.description,
      isUser: false,
      isFactoryModified: true,
      params: normalizeParams(ov.params),
    };
  });
}

export function saveFactoryOverride(
  patchId: string,
  updated: {
    name: string;
    category: SynthPatch['category'];
    author: string;
    description: string;
    params: SynthParameters;
  }
): SynthPatch[] {
  const overrides = loadFactoryOverridesMap();
  overrides[patchId] = {
    name: updated.name,
    category: updated.category,
    author: updated.author,
    description: updated.description,
    params: normalizeParams(updated.params),
    updatedAt: Date.now(),
  };
  saveFactoryOverridesMap(overrides);
  return loadFactoryPatches();
}

export function restoreFactoryPatch(patchId: string): SynthPatch[] {
  const overrides = loadFactoryOverridesMap();
  if (patchId in overrides) {
    delete overrides[patchId];
    saveFactoryOverridesMap(overrides);
  }
  return loadFactoryPatches();
}

export function loadAllPatches(): SynthPatch[] {
  return [...loadFactoryPatches(), ...loadUserPresets()];
}

export interface PresetCatalogEntry {
  name: string;
  category: string;
  type: 'Factory' | 'User';
  bank: string;
  slot: string;
  pc: number;
}

export function resolvePatchPc(
  patchId: string,
  fallbackIndex: number,
  pcMap: Record<number, string>
): number {
  for (const [pcStr, mappedId] of Object.entries(pcMap)) {
    if (mappedId === patchId) return Number(pcStr);
  }
  return Math.max(0, Math.min(127, fallbackIndex));
}

export function buildPresetCatalog(
  patches: SynthPatch[],
  pcMap: Record<number, string>
): PresetCatalogEntry[] {
  return patches.map((patch, idx) => ({
    name: patch.name,
    category: patch.category,
    type: patch.isUser ? 'User' : 'Factory',
    bank: patch.isUser ? 'Bank B (User)' : 'Bank A (Factory)',
    slot: patch.number,
    pc: resolvePatchPc(patch.id, idx, pcMap),
  }));
}

function escapeCsvField(value: string | number): string {
  const str = String(value);
  if (/[",\n\r]/.test(str)) {
    return `"${str.replace(/"/g, '""')}"`;
  }
  return str;
}

export function exportPresetListCsv(
  patches: SynthPatch[],
  pcMap: Record<number, string>
): string {
  const rows = buildPresetCatalog(patches, pcMap);
  const header = ['Name', 'Category', 'Factory/User', 'Bank', 'PC'].join(',');
  const body = rows.map((row) =>
    [
      escapeCsvField(row.name),
      escapeCsvField(row.category),
      escapeCsvField(row.type),
      escapeCsvField(row.bank),
      escapeCsvField(row.pc),
    ].join(',')
  );
  return [header, ...body].join('\n');
}

export function exportPresetListJson(
  patches: SynthPatch[],
  pcMap: Record<number, string>
): string {
  return JSON.stringify(
    {
      format: 'sycore-rs802-presets',
      version: 3,
      exportedAt: new Date().toISOString(),
      presets: patches.map((patch, idx) => ({
        name: patch.name,
        category: patch.category,
        factoryOrUser: patch.isUser ? 'User' : 'Factory',
        bank: patch.isUser ? 'Bank B (User)' : 'Bank A (Factory)',
        slot: patch.number,
        pc: resolvePatchPc(patch.id, idx, pcMap),
        author: patch.author,
        description: patch.description,
        isUser: Boolean(patch.isUser),
        params: patch.params,
      })),
    },
    null,
    2
  );
}

export function exportUserPresetsJson(
  presets: SynthPatch[],
  allPatches: SynthPatch[] = presets,
  pcMap: Record<number, string> = {}
): string {
  return JSON.stringify(
    {
      format: 'sycore-rs802-bank',
      version: 3,
      exportedAt: new Date().toISOString(),
      presets: presets.map((p) => {
        const idx = allPatches.findIndex((item) => item.id === p.id);
        return {
          ...p,
          isUser: Boolean(p.isUser),
          factoryOrUser: p.isUser ? 'User' : 'Factory',
          bank: p.isUser ? 'Bank B (User)' : 'Bank A (Factory)',
          pc: resolvePatchPc(p.id, idx >= 0 ? idx : 0, pcMap),
        };
      }),
    },
    null,
    2
  );
}

export function parseImportedPresetsJson(jsonText: string): SynthPatch[] {
  const parsed = JSON.parse(jsonText);
  const list: unknown[] = Array.isArray(parsed)
    ? parsed
    : Array.isArray(parsed?.presets)
    ? parsed.presets
    : [];

  return list
    .filter((item): item is Partial<SynthPatch> => Boolean(item && typeof item === 'object'))
    .map((item: Partial<SynthPatch>, idx: number) => ({
      id: `u-${Date.now()}-${idx}-${Math.random().toString(36).slice(2, 6)}`,
      number: 'U00',
      name: String(item.name || `IMPORTED ${idx + 1}`).toUpperCase().slice(0, 24),
      category:
        item.category && PATCH_CATEGORIES.includes(item.category)
          ? item.category
          : 'DRONE',
      author: String(item.author || 'USER').toUpperCase().slice(0, 16),
      description: String(item.description || 'Imported custom atmospheric preset.').slice(0, 140),
      isUser: true,
      createdAt: Date.now(),
      params: normalizeParams(item.params),
    }));
}

export function paramsEqual(a: SynthParameters, b: SynthParameters): boolean {
  const keys = Object.keys(DEFAULT_INIT_PARAMS) as (keyof SynthParameters)[];
  for (const key of keys) {
    if (key === 'switch2') {
      continue;
    }
    if (key === 'modMatrix') {
      const ma = a.modMatrix;
      const mb = b.modMatrix;
      for (const src of ['pitchWheel', 'modWheel', 'lfo', 'adsr'] as const) {
        if (ma[src].dest !== mb[src].dest) return false;
        if (Math.abs(ma[src].amount - mb[src].amount) > 0.01) return false;
      }
      continue;
    }
    const va = a[key];
    const vb = b[key];
    if (typeof va === 'number' && typeof vb === 'number') {
      if (Math.abs(va - vb) > 0.001) return false;
    } else if (va !== vb) {
      return false;
    }
  }
  return true;
}
