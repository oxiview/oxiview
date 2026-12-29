// Browser transport and decode only. Layout, sampling and visible pixels belong to oxiview.
const MiB = 1024 * 1024;
const defaults = {
  concurrency: 3, maxBytes: 12 * MiB, maxPixels: 16 * 1024 * 1024,
  maxDimension: 4096, maxDecodedPixels: 4 * 1024 * 1024, cacheBytes: 32 * MiB,
};

function requireImage(condition, reason) {
  if (!condition) throw new Error(reason);
}

// Inspect the encoded dimensions before invoking an image decoder. Accept still
// WebP and PNG only, including WebP with alpha and the lossless VP8L encoding.
export function imageInfo(bytes) {
  requireImage(bytes.byteLength >= 24, 'Truncated image');
  const data = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const u32 = offset => data.getUint32(offset, true);
  const tag = offset => String.fromCharCode(...bytes.subarray(offset, offset + 4));
  if (data.getUint32(0) === 0x89504e47 && data.getUint32(4) === 0x0d0a1a0a && tag(12) === 'IHDR') {
    return {width: data.getUint32(16), height: data.getUint32(20), type: 'image/png'};
  }
  requireImage(tag(0) === 'RIFF' && tag(8) === 'WEBP' && u32(4) + 8 === bytes.length, 'Invalid WebP');
  let canvas;
  for (let i = 12; i + 8 <= bytes.length;) {
    const chunk = tag(i), len = u32(i + 4), start = i + 8;
    requireImage(start + len <= bytes.length, 'Truncated WebP');
    let width, height;
    if (chunk === 'VP8X' && len === 10) {
      requireImage(!(bytes[start] & 2), 'Animated WebP is unsupported');
      canvas = [(u32(start + 4) & 0xffffff) + 1, (u32(start + 6) >>> 8) + 1];
    } else if (chunk === 'VP8L' && len >= 5 && bytes[start] === 47) {
      const bits = u32(start + 1);
      width = (bits & 16383) + 1;
      height = ((bits >>> 14) & 16383) + 1;
    } else if (chunk === 'VP8 ' && len >= 10 && (u32(start + 3) & 0xffffff) === 0x2a019d) {
      width = data.getUint16(start + 6, true) & 16383;
      height = data.getUint16(start + 8, true) & 16383;
    }
    if (width && height) {
      requireImage(!canvas || (canvas[0] === width && canvas[1] === height), 'WebP dimensions disagree');
      return {width, height, type: 'image/webp'};
    }
    i = start + len + (len & 1);
  }
  throw new Error('Missing WebP pixels');
}

function resolveAsset(path, root, origins) {
  const url = new URL(path, root);
  requireImage(!url.username && !url.password && !url.hash, 'Unexpected URL credentials or fragment');
  if (/^https:\/\//i.test(path)) {
    requireImage(origins.has(url.origin), 'Untrusted image origin');
  } else {
    requireImage(path.startsWith('assets/') && !/[\\%]/.test(path.split('?')[0]) &&
      !path.split('?')[0].split('/').some(s => s === '..' || s === '.') &&
      url.origin === root.origin && url.pathname.startsWith(root.pathname + 'assets/'),
      'Image is outside the site asset directory');
  }
  return url.href;
}

function dimensions(width, height, scale, limits) {
  const factor = Math.min(1, scale, limits.maxDimension / Math.max(width, height),
    Math.sqrt(limits.maxDecodedPixels / (width * height)));
  return {width: Math.max(1, Math.floor(width * factor)), height: Math.max(1, Math.floor(height * factor))};
}

function select(key, record, box, dpr, pool) {
  requireImage(record && Number.isSafeInteger(record.width) && record.width > 0 &&
    Number.isSafeInteger(record.height) && record.height > 0, 'Missing image dimensions');
  const scale = key.startsWith('assets/stack/') ? 1 :
    dpr * Math.max(box.width / record.width, box.height / record.height);
  const needed = dimensions(record.width, record.height, scale, pool.limits);
  const options = [...(record.variants || []), record];
  const asset = options.find(v => v.width >= needed.width && v.height >= needed.height) || record;
  const url = resolveAsset(asset.path || key, pool.root, pool.origins);
  const reduced = !record.variants?.length && scale < 1 && !key.startsWith('assets/stack/');
  // Quantize single-source decodes to avoid replacing them on every resize pixel.
  const level = reduced ? Math.min(1, Math.ceil(needed.width / 128) * 128 / asset.width) : 1;
  const size = dimensions(asset.width, asset.height, level, pool.limits);
  return {asset, url, ...size, id: [url, asset.sha256, size.width, size.height].join('|')};
}

async function receive(response, asset, limit) {
  requireImage(response.ok && !response.redirected && response.type !== 'opaque', 'Image fetch failed: ' + response.status);
  const type = response.headers.get('content-type')?.split(';')[0].trim().toLowerCase();
  requireImage(type === 'image/webp' || type === 'image/png', 'Unsupported image type');
  requireImage(!asset.type || asset.type === type, 'Image MIME mismatch');
  requireImage(Number(response.headers.get('content-length')) <= limit, 'Image exceeds byte limit');
  const reader = response.body?.getReader();
  requireImage(reader, 'Image response has no body');
  let length = 0;
  const chunks = [];
  try {
    for (;;) {
      const {value, done} = await reader.read();
      if (done) break;
      length += value.byteLength;
      requireImage(length <= limit, 'Image exceeds byte limit');
      chunks.push(value);
    }
  } catch (error) {
    await reader.cancel().catch(() => {});
    throw error;
  } finally {
    reader.releaseLock();
  }
  requireImage(asset.bytes == null || length === asset.bytes, 'Unexpected image size');
  const bytes = new Uint8Array(length);
  let offset = 0;
  for (const chunk of chunks) {
    bytes.set(chunk, offset);
    offset += chunk.length;
  }
  if (asset.sha256) {
    const hash = await crypto.subtle.digest('SHA-256', bytes);
    const hex = Array.from(new Uint8Array(hash), b => b.toString(16).padStart(2,'0')).join('');
    requireImage(hex === asset.sha256, 'Image integrity mismatch');
  }
  return {bytes, type};
}

// This offscreen scratch buffer converts to straight sRGB RGBA8. It never
// presents UI and is retired before the next asynchronous decode completes.
async function decodePixels(bytes, {width, height}, type) {
  const bitmap = await createImageBitmap(new Blob([bytes], {type}), {
    resizeWidth: width, resizeHeight: height, resizeQuality: 'high',
    premultiplyAlpha: 'none', colorSpaceConversion: 'default',
  });
  try {
    const scratch = new OffscreenCanvas(width, height);
    const context = scratch.getContext('2d', {colorSpace: 'srgb', willReadFrequently: true});
    requireImage(context, 'Image pixel conversion is unavailable');
    context.drawImage(bitmap, 0, 0, width, height);
    const data = context.getImageData(0, 0, width, height, {colorSpace: 'srgb'}).data;
    return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
  } finally {
    bitmap.close();
  }
}

// update() receives the complete visible set in CSS pixels, in descending
// priority. An optional lookahead row can follow the visible rows.
export class ImagePool {
  constructor({root, manifest, signal, deliver, onError = () => {}, allowedOrigins = [],
               fetch = globalThis.fetch.bind(globalThis), decode = decodePixels,
               dpr = () => globalThis.devicePixelRatio || 1, ...limits}) {
    this.root = new URL(root, globalThis.location?.href);
    if (!this.root.pathname.endsWith('/')) this.root.pathname += '/';
    this.origins = new Set(Array.from(allowedOrigins, origin => new URL(origin).origin));
    this.manifest = manifest;
    this.deliver = deliver;
    this.onError = onError;
    this.fetch = fetch;
    this.decode = decode;
    this.dpr = typeof dpr === 'function' ? dpr : () => dpr;
    this.limits = {...defaults, ...limits};
    for (const key of Object.keys(defaults)) {
      const n = this.limits[key];
      requireImage(Number.isSafeInteger(n) && n >= (key === 'cacheBytes' ? 0 : 1), 'Invalid ' + key);
    }
    this.wanted = new Map();
    this.shown = new Map();
    this.jobs = new Map();
    this.failed = new Set();
    this.cache = new Map();
    this.active = 0;
    this.closed = false;
    this.counters = {requests: 0, errors: 0, cancelled: 0, cacheHits: 0, evictions: 0,
      fetchedBytes: 0, decodedBytes: 0, peakDecodedBytes: 0, deliveries: 0};
    this.signal = signal;
    this.abort = () => this.dispose();
    if (signal?.aborted) this.dispose();
    else signal?.addEventListener('abort', this.abort, {once: true});
  }

  update(requests) {
    if (this.closed) return;
    const next = new Map();
    const dpr = this.dpr();
    requireImage(Number.isFinite(dpr) && dpr > 0, 'Invalid pixel ratio');
    for (const {key, width, height} of requests) {
      if (!(width > 0 && height > 0 && Number.isFinite(width + height))) continue;
      try {
        const record = Object.hasOwn(this.manifest, key) ? this.manifest[key] : null;
        const task = select(key, record, {width, height}, dpr, this);
        const old = next.get(key);
        if (!old || task.width > old.width) next.set(key, task);
      } catch (error) {
        this.onError(key, error);
      }
    }
    this.wanted = next;
    const ids = new Set([...next.values()].map(task => task.id));
    for (const [id, controller] of this.jobs) {
      if (!ids.has(id)) {
        this.jobs.delete(id);
        this.counters.cancelled++;
        controller.abort();
      }
    }
    for (const id of this.failed) if (!ids.has(id)) this.failed.delete(id);
    for (const key of this.shown.keys()) if (!next.has(key)) this.release(key);
    this.drain();
  }

  release(key) {
    this.shown.delete(key);
    this.deliver(key, 0, 0, null);
  }

  drain() {
    if (this.closed) return;
    for (const [key, task] of this.wanted) {
      const {id} = task;
      if (this.shown.get(key)?.id === id || this.failed.has(id) || this.jobs.has(id)) continue;
      const pixels = this.cache.get(id);
      if (pixels) {
        this.cache.delete(id);
        this.cache.set(id, pixels);
        this.counters.cacheHits++;
        this.publish(key, task, pixels);
      } else if (this.active < this.limits.concurrency) {
        const controller = new AbortController();
        this.jobs.set(id, controller);
        this.active++;
        this.load(task, controller);
      }
    }
  }

  async load(task, controller) {
    const {id, url, asset, width, height} = task;
    const {signal} = controller;
    try {
      const limit = this.limits.maxBytes;
      requireImage(!(asset.bytes > limit), 'Image exceeds byte limit');
      this.counters.requests++;
      const response = await this.fetch(url, {mode: 'cors', credentials: 'omit',
        redirect: 'error', referrerPolicy: 'no-referrer', signal});
      signal.throwIfAborted();
      const {bytes, type} = await receive(response, asset, limit);
      this.counters.fetchedBytes += bytes.length;
      signal.throwIfAborted();
      const info = imageInfo(bytes);
      requireImage(info.type === type && info.width === asset.width && info.height === asset.height,
        'Image and manifest disagree');
      requireImage(info.width * info.height <= this.limits.maxPixels, 'Image exceeds pixel limit');
      const pixels = await this.decode(bytes, {width, height}, type, signal);
      signal.throwIfAborted();
      requireImage(pixels instanceof Uint8Array && pixels.length === width * height * 4, 'Invalid RGBA8 pixels');
      this.remember(id, pixels);
      for (const [key, wanted] of this.wanted) {
        if (wanted.id === id) this.publish(key, task, pixels);
      }
    } catch (error) {
      if (!signal.aborted) {
        controller.abort();
        this.failed.add(id);
        this.counters.errors++;
        for (const [key, wanted] of this.wanted) {
          if (wanted.id === id) this.onError(key, error);
        }
      }
    } finally {
      // An aborted decode can finish after a replacement for the same URL.
      if (this.jobs.get(id) === controller) this.jobs.delete(id);
      this.active--;
      this.drain();
    }
  }

  publish(key, task, pixels) {
    if (this.closed || this.wanted.get(key)?.id !== task.id || this.shown.get(key)?.id === task.id) return;
    this.shown.set(key, task);
    this.counters.deliveries++;
    this.deliver(key, task.width, task.height, pixels);
  }

  remember(id, pixels) {
    const {cacheBytes} = this.limits;
    if (pixels.length > cacheBytes) return;
    while (this.counters.decodedBytes + pixels.length > cacheBytes) {
      // Prefer a retired route over a visible thumbnail. A visible image
      // remains owned by Rust, even if this cache cannot keep another copy.
      const visible = new Set([...this.shown.values()].map(task => task.id));
      const old = [...this.cache.keys()].find(key => !visible.has(key));
      if (!old) return;
      const bytes = this.cache.get(old);
      this.cache.delete(old);
      this.counters.decodedBytes -= bytes.length;
      this.counters.evictions++;
    }
    this.cache.set(id, pixels);
    this.counters.decodedBytes += pixels.length;
    this.counters.peakDecodedBytes = Math.max(this.counters.peakDecodedBytes, this.counters.decodedBytes);
  }

  retry(key) {
    if (key == null) this.failed.clear();
    else this.failed.delete(this.wanted.get(key)?.id);
    this.drain();
  }

  stats() {
    let visibleBytes = 0;
    for (const task of this.shown.values()) visibleBytes += task.width * task.height * 4;
    return {...this.counters, visibleBytes, visible: this.shown.size,
      inFlight: this.active, cached: this.cache.size, failed: this.failed.size};
  }

  dispose() {
    if (this.closed) return;
    this.closed = true;
    this.signal?.removeEventListener('abort', this.abort);
    for (const controller of this.jobs.values()) controller.abort();
    this.counters.cancelled += this.jobs.size;
    this.jobs.clear();
    this.failed.clear();
    this.wanted.clear();
    this.cache.clear();
    this.counters.decodedBytes = 0;
    for (const key of this.shown.keys()) this.release(key);
  }
}
