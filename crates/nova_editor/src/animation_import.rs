use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, Image, ImageFormat, ImageSampler, ImageType},
};
use nova_assets::{AssetId, AssetRegistry};
use nova_core::{SpriteAnimation, SpriteClip, SpriteFrames};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RgbaFrame {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
}

#[derive(Clone, Debug)]
pub(crate) struct DecodedAnimation {
    pub(crate) frames: Vec<RgbaFrame>,
    pub(crate) clip_frames: Vec<u32>,
    pub(crate) fps: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct PackedSheet {
    pub(crate) png_bytes: Vec<u8>,
    pub(crate) frame_size: [u32; 2],
    pub(crate) columns: u32,
    pub(crate) rows: u32,
    pub(crate) frame_count: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct ImportedAnimation {
    pub(crate) asset_id: AssetId,
    pub(crate) sprite_size: [f32; 2],
    pub(crate) animation: SpriteAnimation,
}

pub(crate) fn decode_png_rgba(bytes: &[u8]) -> Result<RgbaFrame, String> {
    let image = Image::from_buffer(
        bytes,
        ImageType::Format(ImageFormat::Png),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::nearest(),
        RenderAssetUsages::MAIN_WORLD,
    )
    .map_err(|error| format!("invalid PNG image: {error}"))?;
    let width = image.width();
    let height = image.height();
    let rgba = image
        .try_into_dynamic()
        .map_err(|error| format!("unsupported PNG format: {error}"))?
        .to_rgba8()
        .into_raw();
    Ok(RgbaFrame {
        width,
        height,
        rgba,
    })
}

pub(crate) fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("image dimensions must be positive".into());
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "image dimensions overflow".to_owned())?;
    if rgba.len() != expected {
        return Err(format!(
            "RGBA buffer length {} does not match {width}x{height}x4",
            rgba.len()
        ));
    }

    let row_bytes = width as usize * 4;
    let mut raw = Vec::with_capacity((row_bytes + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0); // filter type None
        let start = y * row_bytes;
        raw.extend_from_slice(&rgba[start..start + row_bytes]);
    }

    let zlib = zlib_store(&raw);
    let mut out = Vec::with_capacity(64 + zlib.len());
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // RGBA
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_png_chunk(&mut out, *b"IHDR", &ihdr);
    write_png_chunk(&mut out, *b"IDAT", &zlib);
    write_png_chunk(&mut out, *b"IEND", &[]);
    Ok(out)
}

fn zlib_store(data: &[u8]) -> Vec<u8> {
    const MAX_BLOCK: usize = 65535;
    let mut out = Vec::with_capacity(data.len() + (data.len() / MAX_BLOCK + 1) * 5 + 6);
    out.push(0x78);
    out.push(0x01);

    if data.is_empty() {
        out.push(0x01);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(!0u16).to_le_bytes());
    } else {
        let mut offset = 0;
        while offset < data.len() {
            let len = (data.len() - offset).min(MAX_BLOCK);
            let is_final = offset + len == data.len();
            out.push(u8::from(is_final));
            let len16 = len as u16;
            out.extend_from_slice(&len16.to_le_bytes());
            out.extend_from_slice(&(!len16).to_le_bytes());
            out.extend_from_slice(&data[offset..offset + len]);
            offset += len;
        }
    }

    let adler = adler32(data);
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: [u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(&chunk_type);
    out.extend_from_slice(payload);
    let mut crc = crc32_update(0xffff_ffff, &chunk_type);
    crc = crc32_update(crc, payload);
    out.extend_from_slice(&(!crc).to_be_bytes());
}

fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    crc
}

const MAX_GIF_DIMENSION: usize = 4096;
const MAX_GIF_FRAMES: usize = 256;
const MAX_GIF_BYTES: usize = 64 * 1024 * 1024;
const MAX_SHEET_DIMENSION: u32 = 8192;

pub(crate) fn pack_frames_to_sheet(frames: &[RgbaFrame]) -> Result<PackedSheet, String> {
    if frames.is_empty() {
        return Err("animation has no frames".into());
    }
    let cell_w = frames.iter().map(|f| f.width).max().unwrap_or(0);
    let cell_h = frames.iter().map(|f| f.height).max().unwrap_or(0);
    if cell_w == 0 || cell_h == 0 {
        return Err("animation frames must have positive dimensions".into());
    }
    let count = frames.len() as u32;
    let max_cols = (MAX_SHEET_DIMENSION / cell_w).max(1);
    let columns = count.min(8).min(max_cols);
    let rows = count.div_ceil(columns);
    let sheet_w = cell_w
        .checked_mul(columns)
        .ok_or_else(|| "sprite sheet width overflow".to_owned())?;
    let sheet_h = cell_h
        .checked_mul(rows)
        .ok_or_else(|| "sprite sheet height overflow".to_owned())?;
    if sheet_w > MAX_SHEET_DIMENSION || sheet_h > MAX_SHEET_DIMENSION {
        return Err(format!(
            "packed sprite sheet ({sheet_w}x{sheet_h}) exceeds maximum size ({MAX_SHEET_DIMENSION}x{MAX_SHEET_DIMENSION})"
        ));
    }
    let mut rgba = vec![0u8; (sheet_w as usize) * (sheet_h as usize) * 4];

    for (index, frame) in frames.iter().enumerate() {
        let col = (index as u32) % columns;
        let row = (index as u32) / columns;
        let offset_x = col * cell_w + (cell_w - frame.width) / 2;
        let offset_y = row * cell_h + (cell_h - frame.height) / 2;
        for y in 0..frame.height {
            let src_start = (y as usize) * (frame.width as usize) * 4;
            let dst_start =
                (((offset_y + y) as usize) * (sheet_w as usize) + (offset_x as usize)) * 4;
            let len = (frame.width as usize) * 4;
            rgba[dst_start..dst_start + len]
                .copy_from_slice(&frame.rgba[src_start..src_start + len]);
        }
    }

    let png_bytes = encode_png_rgba(sheet_w, sheet_h, &rgba)?;
    Ok(PackedSheet {
        png_bytes,
        frame_size: [cell_w, cell_h],
        columns,
        rows,
        frame_count: count,
    })
}

pub(crate) fn decode_gif_frames(bytes: &[u8]) -> Result<DecodedAnimation, String> {
    if bytes.len() < 13 || (&bytes[0..6] != b"GIF87a" && &bytes[0..6] != b"GIF89a") {
        return Err("invalid GIF header".into());
    }
    let canvas_w = u16::from_le_bytes([bytes[6], bytes[7]]) as usize;
    let canvas_h = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
    if canvas_w == 0 || canvas_h == 0 {
        return Err("GIF has zero canvas dimensions".into());
    }
    if canvas_w > MAX_GIF_DIMENSION || canvas_h > MAX_GIF_DIMENSION {
        return Err(format!(
            "GIF canvas ({canvas_w}x{canvas_h}) exceeds maximum {MAX_GIF_DIMENSION}x{MAX_GIF_DIMENSION}"
        ));
    }
    let frame_bytes = canvas_w
        .checked_mul(canvas_h)
        .and_then(|pixels| pixels.checked_mul(4))
        .filter(|&bytes| bytes <= MAX_GIF_BYTES)
        .ok_or_else(|| "GIF frame exceeds memory budget".to_owned())?;
    let packed = bytes[10];
    let has_gct = (packed & 0x80) != 0;
    let gct_len = if has_gct {
        1usize << ((packed & 0x07) + 1)
    } else {
        0
    };
    let mut pos = 13usize;
    let global_table = if has_gct {
        let end = pos
            .checked_add(gct_len * 3)
            .filter(|&e| e <= bytes.len())
            .ok_or_else(|| "truncated GIF global color table".to_owned())?;
        let table = &bytes[pos..end];
        pos = end;
        Some(table)
    } else {
        None
    };

    let mut canvas = vec![0u8; frame_bytes];
    let mut frames = Vec::new();
    let mut total_bytes: usize = 0;
    let mut delays_cs: Vec<u16> = Vec::new();

    let mut disposal: u8 = 0;
    let mut transparent_index: Option<u8> = None;
    let mut delay_cs: u16 = 10;

    while pos < bytes.len() {
        match bytes[pos] {
            0x3B => break, // Trailer
            0x21 => {
                // Extension
                if pos + 2 > bytes.len() {
                    break;
                }
                let label = bytes[pos + 1];
                pos += 2;
                if label == 0xF9 {
                    // Graphic Control Extension
                    if pos >= bytes.len() {
                        break;
                    }
                    let block_size = bytes[pos] as usize;
                    pos += 1;
                    if block_size >= 4 && pos + block_size <= bytes.len() {
                        let gce = &bytes[pos..pos + block_size];
                        disposal = (gce[0] >> 2) & 0x07;
                        let has_transparent = (gce[0] & 0x01) != 0;
                        delay_cs = u16::from_le_bytes([gce[1], gce[2]]);
                        transparent_index = has_transparent.then_some(gce[3]);
                    }
                    pos = (pos + block_size).min(bytes.len());
                    skip_gif_sub_blocks(bytes, &mut pos);
                } else {
                    skip_gif_sub_blocks(bytes, &mut pos);
                }
            }
            0x2C => {
                // Image Descriptor
                if pos + 10 > bytes.len() {
                    return Err("truncated GIF image descriptor".into());
                }
                let left = u16::from_le_bytes([bytes[pos + 1], bytes[pos + 2]]) as usize;
                let top = u16::from_le_bytes([bytes[pos + 3], bytes[pos + 4]]) as usize;
                let width = u16::from_le_bytes([bytes[pos + 5], bytes[pos + 6]]) as usize;
                let height = u16::from_le_bytes([bytes[pos + 7], bytes[pos + 8]]) as usize;
                let img_packed = bytes[pos + 9];
                pos += 10;

                let has_lct = (img_packed & 0x80) != 0;
                let interlaced = (img_packed & 0x40) != 0;
                let lct_len = if has_lct {
                    1usize << ((img_packed & 0x07) + 1)
                } else {
                    0
                };
                let palette = if has_lct {
                    let end = pos
                        .checked_add(lct_len * 3)
                        .filter(|&e| e <= bytes.len())
                        .ok_or_else(|| "truncated GIF local color table".to_owned())?;
                    let table = &bytes[pos..end];
                    pos = end;
                    table
                } else {
                    global_table.ok_or_else(|| "GIF frame missing color table".to_owned())?
                };

                if pos >= bytes.len() {
                    return Err("truncated GIF LZW minimum code size".into());
                }
                let min_code_size = bytes[pos];
                pos += 1;
                let compressed = read_gif_sub_blocks(bytes, &mut pos);
                let indices = lzw_decode(&compressed, min_code_size, width * height)?;

                let previous_canvas = (disposal == 3).then(|| canvas.clone());

                let mut src_row_for_y = vec![0usize; height];
                if interlaced {
                    let mut src = 0usize;
                    for (start, step) in [(0, 8), (4, 8), (2, 4), (1, 2)] {
                        let mut y = start;
                        while y < height {
                            src_row_for_y[y] = src;
                            src += 1;
                            y += step;
                        }
                    }
                } else {
                    for (y, slot) in src_row_for_y.iter_mut().enumerate() {
                        *slot = y;
                    }
                }

                for (y, &src_y) in src_row_for_y.iter().enumerate() {
                    let cy = top + y;
                    if cy >= canvas_h {
                        continue;
                    }
                    for x in 0..width {
                        let cx = left + x;
                        if cx >= canvas_w {
                            continue;
                        }
                        let Some(&color_idx) = indices.get(src_y * width + x) else {
                            continue;
                        };
                        if transparent_index == Some(color_idx) {
                            continue;
                        }
                        let pal_off = usize::from(color_idx) * 3;
                        if pal_off + 2 < palette.len() {
                            let dst = (cy * canvas_w + cx) * 4;
                            canvas[dst] = palette[pal_off];
                            canvas[dst + 1] = palette[pal_off + 1];
                            canvas[dst + 2] = palette[pal_off + 2];
                            canvas[dst + 3] = 255;
                        }
                    }
                }

                if frames.len() >= MAX_GIF_FRAMES {
                    return Err(format!(
                        "GIF exceeds maximum frame limit of {MAX_GIF_FRAMES}"
                    ));
                }
                total_bytes = total_bytes
                    .checked_add(frame_bytes)
                    .filter(|&used| used <= MAX_GIF_BYTES)
                    .ok_or_else(|| "GIF animation exceeds 64 MiB memory budget".to_owned())?;
                frames.push(RgbaFrame {
                    width: canvas_w as u32,
                    height: canvas_h as u32,
                    rgba: canvas.clone(),
                });
                delays_cs.push(delay_cs);

                match disposal {
                    2 => {
                        for y in 0..height {
                            let cy = top + y;
                            if cy >= canvas_h {
                                continue;
                            }
                            for x in 0..width {
                                let cx = left + x;
                                if cx >= canvas_w {
                                    continue;
                                }
                                let dst = (cy * canvas_w + cx) * 4;
                                canvas[dst..dst + 4].fill(0);
                            }
                        }
                    }
                    3 => {
                        if let Some(prev) = previous_canvas {
                            canvas = prev;
                        }
                    }
                    _ => {}
                }

                disposal = 0;
                transparent_index = None;
                delay_cs = 10;
            }
            0x00 => pos += 1,
            _ => break,
        }
    }

    if frames.is_empty() {
        return Err("GIF contains no frames".into());
    }

    let normalized_delays: Vec<u32> = delays_cs
        .into_iter()
        .map(|cs| if cs == 0 { 10 } else { u32::from(cs) })
        .collect();
    let min_cs = normalized_delays.iter().copied().min().unwrap_or(10).max(2);
    let max_cs = normalized_delays.iter().copied().max().unwrap_or(10);
    let (fps, clip_frames) = if min_cs == max_cs {
        let fps = (100.0 / min_cs as f32).round().clamp(1.0, 60.0) as u32;
        (fps, (0..frames.len() as u32).collect())
    } else {
        const MAX_CLIP_ENTRIES: usize = 512;
        let total_cs: f32 = normalized_delays.iter().map(|&d| d as f32).sum();
        let min_step_cs = (100.0 / 30.0_f32).max(min_cs as f32);
        let budget_step_cs =
            total_cs / (MAX_CLIP_ENTRIES.saturating_sub(frames.len()).max(1) as f32);
        let step_cs = min_step_cs.max(budget_step_cs);
        let fps = (100.0 / step_cs).round().clamp(1.0, 30.0) as u32;
        let effective_step_cs = 100.0 / (fps as f32);
        let mut sequence = Vec::new();
        for (idx, &delay) in normalized_delays.iter().enumerate() {
            let repeats = ((delay as f32) / effective_step_cs)
                .round()
                .clamp(1.0, 32.0) as usize;
            let remaining_frames = normalized_delays.len() - idx - 1;
            let allowed = MAX_CLIP_ENTRIES
                .saturating_sub(sequence.len())
                .saturating_sub(remaining_frames)
                .max(1);
            for _ in 0..repeats.min(allowed) {
                sequence.push(idx as u32);
            }
        }
        (fps, sequence)
    };

    Ok(DecodedAnimation {
        frames,
        clip_frames,
        fps,
    })
}

fn skip_gif_sub_blocks(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() {
        let size = bytes[*pos] as usize;
        *pos += 1;
        if size == 0 {
            break;
        }
        *pos = (*pos + size).min(bytes.len());
    }
}

fn read_gif_sub_blocks(bytes: &[u8], pos: &mut usize) -> Vec<u8> {
    let mut out = Vec::new();
    while *pos < bytes.len() {
        let size = bytes[*pos] as usize;
        *pos += 1;
        if size == 0 {
            break;
        }
        let end = (*pos + size).min(bytes.len());
        out.extend_from_slice(&bytes[*pos..end]);
        *pos = end;
    }
    out
}

fn lzw_decode(data: &[u8], min_code_size: u8, expected_pixels: usize) -> Result<Vec<u8>, String> {
    if !(2..=8).contains(&min_code_size) {
        return Err(format!("invalid GIF LZW code size {min_code_size}"));
    }
    let clear_code = 1u16 << min_code_size;
    let eoi_code = clear_code + 1;

    let mut code_size = min_code_size + 1;
    let mut next_code = eoi_code + 1;
    let mut table: Vec<Vec<u8>> = (0..clear_code).map(|i| vec![i as u8]).collect();
    table.push(Vec::new()); // clear
    table.push(Vec::new()); // eoi

    let mut output = Vec::with_capacity(expected_pixels);
    let mut bit_pos: usize = 0;
    let mut prev_entry: Option<Vec<u8>> = None;

    let read_code = |bit_pos: &mut usize, width: u8| -> Option<u16> {
        let width = usize::from(width);
        if *bit_pos + width > data.len() * 8 {
            return None;
        }
        let mut code = 0u16;
        for i in 0..width {
            let byte = data[(*bit_pos + i) / 8];
            let bit = (byte >> ((*bit_pos + i) % 8)) & 1;
            code |= u16::from(bit) << i;
        }
        *bit_pos += width;
        Some(code)
    };

    while let Some(code) = read_code(&mut bit_pos, code_size) {
        if code == clear_code {
            table.truncate(usize::from(eoi_code) + 1);
            code_size = min_code_size + 1;
            next_code = eoi_code + 1;
            prev_entry = None;
            continue;
        }
        if code == eoi_code {
            break;
        }

        let entry = if usize::from(code) < table.len() {
            table[usize::from(code)].clone()
        } else if code == next_code {
            let mut e = prev_entry
                .clone()
                .ok_or_else(|| "corrupt GIF LZW stream".to_owned())?;
            e.push(e[0]);
            e
        } else {
            return Err("corrupt GIF LZW code".into());
        };

        output.extend_from_slice(&entry);

        if let Some(prev) = prev_entry {
            if next_code < 4096 {
                let mut new_entry = prev;
                new_entry.push(entry[0]);
                table.push(new_entry);
                next_code += 1;
                if next_code == (1u16 << code_size) && code_size < 12 {
                    code_size += 1;
                }
            }
        }
        prev_entry = Some(entry);
        if output.len() >= expected_pixels {
            break;
        }
    }

    Ok(output)
}

fn sanitize_stem(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "animation".into()
    } else {
        trimmed.into()
    }
}

fn write_and_import_png(
    asset_root: &Path,
    stem: &str,
    png_bytes: &[u8],
) -> Result<AssetId, String> {
    fs::create_dir_all(asset_root)
        .map_err(|error| format!("could not create {}: {error}", asset_root.display()))?;
    let base = sanitize_stem(stem);
    let mut candidate = format!("{base}.png");
    let mut counter = 1u32;
    while asset_root.join(&candidate).exists()
        || asset_root.join(format!("{candidate}.meta.ron")).exists()
    {
        candidate = format!("{base}_{counter}.png");
        counter += 1;
    }
    let destination = asset_root.join(&candidate);
    let mut temp = tempfile::NamedTempFile::new_in(asset_root)
        .map_err(|error| format!("could not create temp file: {error}"))?;
    temp.write_all(png_bytes)
        .map_err(|error| format!("could not write PNG: {error}"))?;
    temp.as_file()
        .sync_all()
        .map_err(|error| format!("could not flush PNG: {error}"))?;
    temp.persist_noclobber(&destination)
        .map_err(|error| format!("could not save {}: {}", destination.display(), error.error))?;
    let record = AssetRegistry::import_file(asset_root, &candidate)
        .map_err(|error| format!("could not import {candidate}: {error}"))?;
    Ok(record.id)
}

fn build_animation(
    sheet: &PackedSheet,
    clip_name: &str,
    fps: u32,
    looping: bool,
) -> SpriteAnimation {
    let mut clips = BTreeMap::new();
    clips.insert(
        clip_name.to_owned(),
        SpriteClip {
            frames: (0..sheet.frame_count).collect(),
            fps: fps.max(1),
            looping,
        },
    );
    SpriteAnimation {
        frames: SpriteFrames::Grid {
            frame_size: sheet.frame_size,
            columns: sheet.columns,
            rows: sheet.rows,
        },
        clips,
        initial_clip: clip_name.to_owned(),
        triggers: Vec::new(),
    }
}

pub(crate) fn import_sprite_sheet_png(
    asset_root: &Path,
    source: &Path,
    columns: u32,
    rows: u32,
    fps: u32,
    looping: bool,
) -> Result<ImportedAnimation, String> {
    if columns == 0 || rows == 0 {
        return Err("columns and rows must be at least 1".into());
    }
    let bytes = fs::read(source)
        .map_err(|error| format!("could not read {}: {error}", source.display()))?;
    let decoded = decode_png_rgba(&bytes)?;
    if columns > decoded.width || rows > decoded.height {
        return Err(format!(
            "sprite sheet ({}x{}) is too small for a {columns}x{rows} grid",
            decoded.width, decoded.height
        ));
    }
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("spritesheet");
    let asset_id = write_and_import_png(asset_root, stem, &bytes)?;
    let frame_w = decoded.width / columns;
    let frame_h = decoded.height / rows;
    let frame_count = columns.saturating_mul(rows).max(1);
    let mut clips = BTreeMap::new();
    clips.insert(
        "default".into(),
        SpriteClip {
            frames: (0..frame_count).collect(),
            fps: fps.max(1),
            looping,
        },
    );
    Ok(ImportedAnimation {
        asset_id,
        sprite_size: [frame_w as f32, frame_h as f32],
        animation: SpriteAnimation {
            frames: SpriteFrames::Grid {
                frame_size: [frame_w, frame_h],
                columns,
                rows,
            },
            clips,
            initial_clip: "default".into(),
            triggers: Vec::new(),
        },
    })
}

pub(crate) fn import_frame_pngs(
    asset_root: &Path,
    sources: &[PathBuf],
    base_name: &str,
    fps: u32,
    looping: bool,
) -> Result<ImportedAnimation, String> {
    if sources.is_empty() {
        return Err("no PNG frames selected".into());
    }
    let mut frames = Vec::with_capacity(sources.len());
    for path in sources {
        let bytes = fs::read(path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        frames.push(decode_png_rgba(&bytes)?);
    }
    save_authored_frames(asset_root, base_name, &frames, fps, looping)
}

pub(crate) fn import_animated_gif(
    asset_root: &Path,
    source: &Path,
    looping: bool,
) -> Result<ImportedAnimation, String> {
    let bytes = fs::read(source)
        .map_err(|error| format!("could not read {}: {error}", source.display()))?;
    let decoded = decode_gif_frames(&bytes)?;
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("gif_anim");
    let mut imported =
        save_authored_frames(asset_root, stem, &decoded.frames, decoded.fps, looping)?;
    if let Some(clip) = imported.animation.clips.get_mut("default") {
        clip.frames = decoded.clip_frames;
    }
    Ok(imported)
}

pub(crate) fn save_authored_frames(
    asset_root: &Path,
    base_name: &str,
    frames: &[RgbaFrame],
    fps: u32,
    looping: bool,
) -> Result<ImportedAnimation, String> {
    let sheet = pack_frames_to_sheet(frames)?;
    let asset_id = write_and_import_png(asset_root, base_name, &sheet.png_bytes)?;
    let animation = build_animation(&sheet, "default", fps, looping);
    Ok(ImportedAnimation {
        asset_id,
        sprite_size: [sheet.frame_size[0] as f32, sheet.frame_size[1] as f32],
        animation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_rgba_png_and_packs_frames() {
        let f0 = RgbaFrame {
            width: 2,
            height: 2,
            rgba: vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 128,
            ],
        };
        let f1 = RgbaFrame {
            width: 2,
            height: 2,
            rgba: vec![
                10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 255,
            ],
        };
        let png = encode_png_rgba(2, 2, &f0.rgba).unwrap();
        let decoded = decode_png_rgba(&png).unwrap();
        assert_eq!(decoded, f0);

        let dir = tempfile::tempdir().unwrap();
        let imported = save_authored_frames(dir.path(), "hero_walk", &[f0, f1], 8, true).unwrap();
        assert_eq!(imported.sprite_size, [2.0, 2.0]);
        assert_eq!(
            imported.animation.frames,
            SpriteFrames::Grid {
                frame_size: [2, 2],
                columns: 2,
                rows: 1,
            }
        );
        assert_eq!(imported.animation.clips["default"].frames, vec![0, 1]);
        assert_eq!(imported.animation.clips["default"].fps, 8);
    }

    #[test]
    fn decodes_minimal_two_frame_animated_gif() {
        // Minimal valid 2-frame 1x1 GIF89a with 10cs (10 FPS) delay:
        // Frame 0: red (index 0), Frame 1: blue (index 1)
        let gif: Vec<u8> = vec![
            b'G', b'I', b'F', b'8', b'9', b'a', // Header
            1, 0, 1, 0, // 1x1 canvas
            0x80, 0, 0, // GCT flag, 2 colors
            255, 0, 0, // Color 0: red
            0, 0, 255, // Color 1: blue
            // Frame 0 GCE: delay 10cs (0x0A, 0x00)
            0x21, 0xF9, 4, 0x00, 10, 0, 0, 0, // Frame 0 Image Descriptor
            0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0x00,
            // LZW min code size 2, data: clear(4), 0, eoi(5) -> bits: 100 | 000 | 101 = 0x04, 0x05 -> packed 3-bit codes:
            // bit0..2=4(100), bit3..5=0(000), bit6..8=5(101) => byte0 = 0b01000100 = 0x44, byte1 = 0b00000001 = 0x01
            2, 2, 0x44, 0x01, 0x00, // Frame 1 GCE: delay 10cs
            0x21, 0xF9, 4, 0x00, 10, 0, 0, 0, // Frame 1 Image Descriptor
            0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0x00,
            // LZW: clear(4), 1(001), eoi(5) => bit0..2=100, bit3..5=001, bit6..8=101 => byte0 = 0b01001100 = 0x4C, byte1 = 0x01
            2, 2, 0x4C, 0x01, 0x00, // Trailer
            0x3B,
        ];
        let decoded = decode_gif_frames(&gif).unwrap();
        assert_eq!(decoded.frames.len(), 2);
        assert_eq!(decoded.fps, 10);
        assert_eq!(decoded.frames[0].rgba, vec![255, 0, 0, 255]);
        assert_eq!(decoded.frames[1].rgba, vec![0, 0, 255, 255]);

        let dir = tempfile::tempdir().unwrap();
        let gif_path = dir.path().join("blink.gif");
        fs::write(&gif_path, &gif).unwrap();
        let assets = dir.path().join("assets");
        let imported = import_animated_gif(&assets, &gif_path, true).unwrap();
        assert_eq!(imported.sprite_size, [1.0, 1.0]);
        assert_eq!(imported.animation.clips["default"].frames, vec![0, 1]);
        assert_eq!(imported.animation.clips["default"].fps, 10);
    }
}
