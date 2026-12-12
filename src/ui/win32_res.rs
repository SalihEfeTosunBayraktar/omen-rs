// Win32 .ico ayrıştırıcı ve 32-bit .res derleyici / Pure-std .ico parser and Win32 .res encoder

const ICO_HEADER_LEN: usize = 6;
const ICO_DIR_ENTRY_LEN: usize = 16;
const ICO_RESERVED_ZERO: u16 = 0;
const ICO_TYPE_ICON: u16 = 1;
const ICO_DIM_256_BYTE: u8 = 0;
const ICO_DIM_256_PX: u32 = 256;

const RES_HEADER_SIZE: u32 = 32;
const RES_ORDINAL_MARKER: u16 = 0xFFFF;
const RES_EMPTY_ORDINAL: u16 = 0x0000;
const RES_TYPE_ICON: u16 = 3;
const RES_TYPE_GROUP_ICON: u16 = 14;
const RES_TYPE_MANIFEST: u16 = 24;
const RES_GROUP_ICON_ID: u16 = 1;
const RES_MANIFEST_ID: u16 = 1;
const RES_MEMORY_FLAGS_ICON: u16 = 0x1030;
const RES_MEMORY_FLAGS_MANIFEST: u16 = 0x0030;
const RES_LANGUAGE_NEUTRAL: u16 = 0x0000;
const RES_LANGUAGE_EN_US: u16 = 0x0409;
const RES_ZERO_U16: u16 = 0;
const RES_ZERO_U32: u32 = 0;
const RES_ALIGN_BYTES: usize = 4;
const GRP_ICON_ENTRY_LEN: usize = 14;

// Doğrulanmış tek .ico görüntü girdisi / Validated single .ico image entry
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcoEntry<'a> {
    pub width: u32,
    pub height: u32,
    pub color_count: u8,
    pub reserved: u8,
    pub planes: u16,
    pub bit_count: u16,
    pub data: &'a [u8],
}

// .ico ikili içeriğini doğrular ve girdilere ayırır / Parses and validates .ico binary entries
pub fn parse_ico_entries(ico: &[u8]) -> Result<Vec<IcoEntry<'_>>, String> {
    if ico.len() < ICO_HEADER_LEN {
        return Err("ico file is shorter than 6-byte header".into());
    }
    let reserved = read_u16_le(ico, 0)?;
    let ico_type = read_u16_le(ico, 2)?;
    let count = usize::from(read_u16_le(ico, 4)?);
    if reserved != ICO_RESERVED_ZERO || ico_type != ICO_TYPE_ICON {
        return Err("invalid ico header signature".into());
    }
    if count == 0 {
        return Err("ico file contains zero icon entries".into());
    }
    let dir_end = ICO_HEADER_LEN
        .checked_add(
            count
                .checked_mul(ICO_DIR_ENTRY_LEN)
                .ok_or_else(|| "ico directory size overflow".to_string())?,
        )
        .ok_or_else(|| "ico directory end overflow".to_string())?;
    if dir_end > ico.len() {
        return Err("ico directory extends past end of file".into());
    }
    let mut entries = Vec::with_capacity(count);
    for idx in 0..count {
        let offset = ICO_HEADER_LEN + idx * ICO_DIR_ENTRY_LEN;
        entries.push(parse_single_entry(ico, offset)?);
    }
    Ok(entries)
}

// .ico dosyasını doğrudan link.exe ile gömülebilir 32-bit Win32 .res ikilisine çevirir / Encodes .ico to Win32 .res
pub fn encode_ico_to_res(ico: &[u8]) -> Result<Vec<u8>, String> {
    encode_ico_and_manifest_to_res(ico, None)
}

// .ico ve isteğe bağlı UTF-8 UAC manifestini 32-bit Win32 .res ikilisine derler / Encodes .ico + RT_MANIFEST
pub fn encode_ico_and_manifest_to_res(
    ico: &[u8],
    manifest_xml: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    let entries = parse_ico_entries(ico)?;
    if entries.len() > usize::from(u16::MAX) {
        return Err("ico contains more entries than u16::MAX".into());
    }
    let manifest_cap = manifest_xml.map_or(0, |m| m.len() + RES_HEADER_SIZE as usize + RES_ALIGN_BYTES);
    let mut out =
        Vec::with_capacity(ico.len() + manifest_cap + entries.len() * (RES_HEADER_SIZE as usize + 16));
    write_empty_res_header(&mut out);

    for (idx, entry) in entries.iter().enumerate() {
        let icon_id = u16::try_from(idx + 1).map_err(|_| "icon resource id overflow".to_string())?;
        write_resource_entry(&mut out, RES_TYPE_ICON, icon_id, RES_MEMORY_FLAGS_ICON, RES_LANGUAGE_NEUTRAL, entry.data)?;
    }
    let group_payload = build_group_icon_payload(&entries)?;
    write_resource_entry(
        &mut out, RES_TYPE_GROUP_ICON, RES_GROUP_ICON_ID, RES_MEMORY_FLAGS_ICON, RES_LANGUAGE_NEUTRAL, &group_payload,
    )?;
    if let Some(xml) = manifest_xml {
        if xml.is_empty() {
            return Err("manifest payload must not be empty".into());
        }
        write_resource_entry(
            &mut out, RES_TYPE_MANIFEST, RES_MANIFEST_ID, RES_MEMORY_FLAGS_MANIFEST, RES_LANGUAGE_EN_US, xml,
        )?;
    }
    Ok(out)
}

fn parse_single_entry(ico: &[u8], offset: usize) -> Result<IcoEntry<'_>, String> {
    let dir = ico
        .get(offset..offset + ICO_DIR_ENTRY_LEN)
        .ok_or_else(|| "ico directory entry out of bounds".to_string())?;
    let width = decode_dim_byte(dir[0]);
    let height = decode_dim_byte(dir[1]);
    let color_count = dir[2];
    let reserved = dir[3];
    let planes = read_u16_le(dir, 4)?;
    let bit_count = read_u16_le(dir, 6)?;
    let bytes_in_res = read_u32_le(dir, 8)? as usize;
    let image_offset = read_u32_le(dir, 12)? as usize;
    if bytes_in_res == 0 {
        return Err("ico entry has zero byte length".into());
    }
    let image_end = image_offset
        .checked_add(bytes_in_res)
        .ok_or_else(|| "ico entry byte range overflow".to_string())?;
    let data = ico
        .get(image_offset..image_end)
        .ok_or_else(|| "ico entry payload out of bounds".to_string())?;
    Ok(IcoEntry {
        width,
        height,
        color_count,
        reserved,
        planes,
        bit_count,
        data,
    })
}

fn build_group_icon_payload(entries: &[IcoEntry<'_>]) -> Result<Vec<u8>, String> {
    let count = u16::try_from(entries.len())
        .map_err(|_| "group icon count overflow".to_string())?;
    let mut buf = Vec::with_capacity(ICO_HEADER_LEN + entries.len() * GRP_ICON_ENTRY_LEN);
    buf.extend_from_slice(&ICO_RESERVED_ZERO.to_le_bytes());
    buf.extend_from_slice(&ICO_TYPE_ICON.to_le_bytes());
    buf.extend_from_slice(&count.to_le_bytes());

    for (idx, entry) in entries.iter().enumerate() {
        let icon_id = u16::try_from(idx + 1)
            .map_err(|_| "group icon entry id overflow".to_string())?;
        let data_len = u32::try_from(entry.data.len())
            .map_err(|_| "icon payload exceeds u32::MAX".to_string())?;
        buf.push(encode_dim_byte(entry.width)?);
        buf.push(encode_dim_byte(entry.height)?);
        buf.push(entry.color_count);
        buf.push(entry.reserved);
        buf.extend_from_slice(&entry.planes.to_le_bytes());
        buf.extend_from_slice(&entry.bit_count.to_le_bytes());
        buf.extend_from_slice(&data_len.to_le_bytes());
        buf.extend_from_slice(&icon_id.to_le_bytes());
    }
    Ok(buf)
}

// 32-bit .res dosya biçimini tanıtan 32 baytlık boş başlık / 32-byte empty header marking 32-bit .res
fn write_empty_res_header(out: &mut Vec<u8>) {
    out.extend_from_slice(&RES_ZERO_U32.to_le_bytes());
    out.extend_from_slice(&RES_HEADER_SIZE.to_le_bytes());
    out.extend_from_slice(&RES_ORDINAL_MARKER.to_le_bytes());
    out.extend_from_slice(&RES_EMPTY_ORDINAL.to_le_bytes());
    out.extend_from_slice(&RES_ORDINAL_MARKER.to_le_bytes());
    out.extend_from_slice(&RES_EMPTY_ORDINAL.to_le_bytes());
    out.extend_from_slice(&RES_ZERO_U32.to_le_bytes());
    out.extend_from_slice(&RES_ZERO_U16.to_le_bytes());
    out.extend_from_slice(&RES_ZERO_U16.to_le_bytes());
    out.extend_from_slice(&RES_ZERO_U32.to_le_bytes());
    out.extend_from_slice(&RES_ZERO_U32.to_le_bytes());
}

fn write_resource_entry(
    out: &mut Vec<u8>,
    type_id: u16,
    name_id: u16,
    memory_flags: u16,
    language_id: u16,
    payload: &[u8],
) -> Result<(), String> {
    let data_size = u32::try_from(payload.len())
        .map_err(|_| "resource payload exceeds u32::MAX".to_string())?;
    out.extend_from_slice(&data_size.to_le_bytes());
    out.extend_from_slice(&RES_HEADER_SIZE.to_le_bytes());
    out.extend_from_slice(&RES_ORDINAL_MARKER.to_le_bytes());
    out.extend_from_slice(&type_id.to_le_bytes());
    out.extend_from_slice(&RES_ORDINAL_MARKER.to_le_bytes());
    out.extend_from_slice(&name_id.to_le_bytes());
    out.extend_from_slice(&RES_ZERO_U32.to_le_bytes());
    out.extend_from_slice(&memory_flags.to_le_bytes());
    out.extend_from_slice(&language_id.to_le_bytes());
    out.extend_from_slice(&RES_ZERO_U32.to_le_bytes());
    out.extend_from_slice(&RES_ZERO_U32.to_le_bytes());
    out.extend_from_slice(payload);
    let pad = (RES_ALIGN_BYTES - (payload.len() % RES_ALIGN_BYTES)) % RES_ALIGN_BYTES;
    out.resize(out.len() + pad, 0);
    Ok(())
}

fn decode_dim_byte(raw: u8) -> u32 {
    if raw == ICO_DIM_256_BYTE {
        ICO_DIM_256_PX
    } else {
        u32::from(raw)
    }
}

fn encode_dim_byte(dim: u32) -> Result<u8, String> {
    if dim == ICO_DIM_256_PX {
        Ok(ICO_DIM_256_BYTE)
    } else if (1..ICO_DIM_256_PX).contains(&dim) {
        Ok(dim as u8)
    } else {
        Err(format!("unsupported ico dimension: {dim}"))
    }
}

fn read_u16_le(slice: &[u8], pos: usize) -> Result<u16, String> {
    let bytes: [u8; 2] = slice
        .get(pos..pos + 2)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| "unexpected EOF reading u16".to_string())?;
    Ok(u16::from_le_bytes(bytes))
}

fn read_u32_le(slice: &[u8], pos: usize) -> Result<u32, String> {
    let bytes: [u8; 4] = slice
        .get(pos..pos + 4)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| "unexpected EOF reading u32".to_string())?;
    Ok(u32::from_le_bytes(bytes))
}
