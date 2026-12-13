// Gömülü Windows .ico ve .res ikili biçimi testleri / Embedded Windows .ico and .res binary tests

use std::fs;
use std::path::PathBuf;

use omen_rs::config::ConfigLoader;
use omen_rs::ui::ico_encoder::{encode_theme_ico, STANDARD_ICO_SIZES};
use omen_rs::ui::win32_res::{encode_ico_and_manifest_to_res, encode_ico_to_res, parse_ico_entries};
use omen_rs::ui::window_icon::build_window_icon_rgba;

const ICO_REL_PATH: &str = "assets/icon/omen-rs.ico";
const MANIFEST_REL_PATH: &str = "assets/icon/omen-rs.manifest";
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const RES_HEADER_LEN: usize = 32;
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_MANIFEST: u16 = 24;
const LANG_EN_US: u16 = 0x0409;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_u16_le(buf: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([buf[offset], buf[offset + 1]])
}

fn read_u32_le(buf: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([buf[offset], buf[offset + 1], buf[offset + 2], buf[offset + 3]])
}

fn read_u32_be(buf: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes([buf[offset], buf[offset + 1], buf[offset + 2], buf[offset + 3]])
}

#[test]
fn checked_in_ico_exists_and_contains_all_five_resolutions() {
    let ico_path = repo_root().join(ICO_REL_PATH);
    assert!(ico_path.is_file(), "expected {} to exist", ico_path.display());

    let bytes = fs::read(&ico_path).expect("ico file should be readable");
    let entries = parse_ico_entries(&bytes).expect("ico file should parse");
    let dims: Vec<(u32, u32)> = entries.iter().map(|e| (e.width, e.height)).collect();
    let expected: Vec<(u32, u32)> = STANDARD_ICO_SIZES.iter().map(|&s| (s, s)).collect();
    assert_eq!(dims, expected);

    for entry in &entries {
        assert_eq!(entry.planes, 1);
        assert_eq!(entry.bit_count, 32);
        if entry.width == 256 {
            assert!(entry.data.starts_with(&PNG_SIGNATURE));
            assert_eq!(read_u32_be(entry.data, 16), 256);
            assert_eq!(read_u32_be(entry.data, 20), 256);
        } else {
            assert_eq!(read_u32_le(entry.data, 0), 40);
            assert_eq!(read_u32_le(entry.data, 4), entry.width);
            assert_eq!(read_u32_le(entry.data, 8), entry.height * 2);
            assert_eq!(read_u16_le(entry.data, 12), 1);
            assert_eq!(read_u16_le(entry.data, 14), 32);
        }
    }
}

#[test]
fn checked_in_ico_matches_theme_default_palette_output() {
    let bundle = ConfigLoader::load_from_dir(&repo_root().join("config"))
        .expect("config should load");
    let regenerated = encode_theme_ico(&bundle.theme, &STANDARD_ICO_SIZES)
        .expect("ico generation should succeed");
    let checked_in = fs::read(repo_root().join(ICO_REL_PATH))
        .expect("checked-in ico should be readable");
    assert_eq!(checked_in, regenerated);
}

#[test]
fn res_encoder_emits_valid_win32_icon_and_group_resources() {
    let ico_bytes = fs::read(repo_root().join(ICO_REL_PATH))
        .expect("checked-in ico should be readable");
    let ico_entries = parse_ico_entries(&ico_bytes).expect("ico should parse");
    let res = encode_ico_to_res(&ico_bytes).expect("res encoding should succeed");

    // 32 baytlık boş 32-bit .res başlığı / 32-byte empty header marking 32-bit .res
    assert!(res.len() > RES_HEADER_LEN);
    assert_eq!(read_u32_le(&res, 0), 0);
    assert_eq!(read_u32_le(&res, 4), RES_HEADER_LEN as u32);
    assert_eq!(read_u16_le(&res, 8), 0xFFFF);
    assert_eq!(read_u16_le(&res, 10), 0);

    let records = parse_res_records(&res);
    assert_eq!(records.len(), ico_entries.len() + 1);

    for (idx, entry) in ico_entries.iter().enumerate() {
        let (type_id, name_id, payload) = records[idx];
        assert_eq!(type_id, RT_ICON);
        assert_eq!(name_id, (idx + 1) as u16);
        assert_eq!(payload, entry.data);
    }

    let (group_type, group_id, group_payload) = records[ico_entries.len()];
    assert_eq!(group_type, RT_GROUP_ICON);
    assert_eq!(group_id, 1);
    assert_eq!(group_payload.len(), 6 + ico_entries.len() * 14);
    assert_eq!(read_u16_le(group_payload, 0), 0);
    assert_eq!(read_u16_le(group_payload, 2), 1);
    assert_eq!(read_u16_le(group_payload, 4), ico_entries.len() as u16);
    for (idx, entry) in ico_entries.iter().enumerate() {
        let off = 6 + idx * 14;
        let expected_dim = if entry.width == 256 { 0 } else { entry.width as u8 };
        assert_eq!(group_payload[off], expected_dim);
        assert_eq!(group_payload[off + 1], expected_dim);
        assert_eq!(read_u32_le(group_payload, off + 8), entry.data.len() as u32);
        assert_eq!(read_u16_le(group_payload, off + 12), (idx + 1) as u16);
    }
}

fn parse_res_records(res: &[u8]) -> Vec<(u16, u16, &[u8])> {
    let mut records = Vec::new();
    let mut pos = RES_HEADER_LEN;
    while pos < res.len() {
        assert_eq!(pos % 4, 0, "res record must be 4-byte aligned");
        let data_size = read_u32_le(res, pos) as usize;
        let header_size = read_u32_le(res, pos + 4) as usize;
        assert_eq!(header_size, RES_HEADER_LEN);
        assert_eq!(read_u16_le(res, pos + 8), 0xFFFF);
        let type_id = read_u16_le(res, pos + 10);
        assert_eq!(read_u16_le(res, pos + 12), 0xFFFF);
        let name_id = read_u16_le(res, pos + 14);
        let data_start = pos + header_size;
        let data_end = data_start + data_size;
        records.push((type_id, name_id, &res[data_start..data_end]));
        let pad = (4 - (data_size % 4)) % 4;
        pos = data_end + pad;
    }
    assert_eq!(pos, res.len());
    records
}

#[test]
fn ico_parser_rejects_malformed_inputs() {
    assert!(parse_ico_entries(&[]).is_err());
    // İmleç türü (type = 2) reddedilmeli / Cursor type (2) must be rejected
    assert!(parse_ico_entries(&[0, 0, 2, 0, 1, 0]).is_err());
    // Sıfır girdi reddedilmeli / Zero count must be rejected
    assert!(parse_ico_entries(&[0, 0, 1, 0, 0, 0]).is_err());
    // Eksik dizin girişi reddedilmeli / Truncated directory must be rejected
    assert!(parse_ico_entries(&[0, 0, 1, 0, 1, 0, 16, 16]).is_err());
    // Taşan ofset reddedilmeli / Out-of-bounds offset must be rejected
    let mut bad_offset = vec![0u8; 22];
    bad_offset[2] = 1;
    bad_offset[4] = 1;
    bad_offset[6] = 16;
    bad_offset[7] = 16;
    bad_offset[14] = 10; // bytes_in_res = 10
    bad_offset[18] = 99; // offset = 99 > 22
    assert!(encode_ico_to_res(&bad_offset).is_err());
}

#[test]
fn res_encoder_embeds_uac_manifest_as_rt_manifest_resource() {
    let ico_bytes = fs::read(repo_root().join(ICO_REL_PATH)).expect("ico should read");
    let manifest_bytes =
        fs::read(repo_root().join(MANIFEST_REL_PATH)).expect("manifest should read");
    let manifest_text = std::str::from_utf8(&manifest_bytes).expect("manifest must be UTF-8");
    assert!(manifest_text.contains("level=\"requireAdministrator\""));
    assert!(manifest_text.contains("PerMonitorV2"));

    let res = encode_ico_and_manifest_to_res(&ico_bytes, Some(&manifest_bytes))
        .expect("res with manifest should encode");
    let records = parse_res_records(&res);
    let (type_id, name_id, payload) = records.last().copied().expect("manifest record expected");
    assert_eq!(type_id, RT_MANIFEST);
    assert_eq!(name_id, 1);
    assert_eq!(payload, manifest_bytes.as_slice());

    // RT_MANIFEST dil kimliği 0x0409 olmalı / Language ID must be 0x0409
    let header_pos = res.len() - ((payload.len() + 3) & !3) - RES_HEADER_LEN;
    assert_eq!(read_u16_le(&res, header_pos + 22), LANG_EN_US);

    // Boş manifest reddedilmeli / Empty manifest must be rejected
    assert!(encode_ico_and_manifest_to_res(&ico_bytes, Some(&[])).is_err());
}

#[test]
fn monochrome_diamond_v_emblem_is_pure_white_and_legible_across_ico_sizes() {
    let bundle = ConfigLoader::load_from_dir(&repo_root().join("config"))
        .expect("config should load");
    // Sıfır boyut sınır durumu boş tampon dönmeli / Zero-size boundary returns empty buffer
    assert!(build_window_icon_rgba(&bundle.theme, 0).is_empty());

    for size in STANDARD_ICO_SIZES {
        let rgba = build_window_icon_rgba(&bundle.theme, size);
        assert_eq!(rgba.len(), (size * size * 4) as usize);
        let (pixels, _) = rgba.as_chunks::<4>();
        let at = |x: u32, y: u32| -> [u8; 4] { pixels[(y * size + x) as usize] };

        // Tüm görünür pikseller düz beyaz (#FFFFFF), saydam pikseller sıfır olmalı / Flat white only
        assert!(pixels.iter().all(|px| {
            if px[3] == 0 {
                *px == [0, 0, 0, 0]
            } else {
                px[0] == 255 && px[1] == 255 && px[2] == 255
            }
        }));
        // Dört köşe saydam olmalı / All four corners must be transparent
        assert_eq!(at(0, 0), [0, 0, 0, 0]);
        assert_eq!(at(size - 1, 0), [0, 0, 0, 0]);
        assert_eq!(at(0, size - 1), [0, 0, 0, 0]);
        assert_eq!(at(size - 1, size - 1), [0, 0, 0, 0]);

        // Elmas üst/sağ kenarı ve V alt ucu yüksek opaklıkta beyaz, V içi boşluk saydam olmalı / Diamond + V checks
        let mid = size / 2;
        let top_y = (size as f32 * 0.08) as u32;
        let right_x = (size as f32 * 0.92) as u32;
        let v_apex_y = (size as f32 * 0.66) as u32;
        let v_hollow_y = (size as f32 * 0.40) as u32;
        assert!(pixels.contains(&[255, 255, 255, 255]), "expected opaque white at {size}px");
        assert!(at(mid, top_y)[3] >= 180, "top diamond border missing at {size}px");
        assert!(at(right_x, mid)[3] >= 180, "right diamond border missing at {size}px");
        assert!(at(mid, v_apex_y)[3] >= 180, "V apex missing at {size}px");
        assert_eq!(at(mid, v_hollow_y)[3], 0, "V hollow must remain clear at {size}px");
    }
}
