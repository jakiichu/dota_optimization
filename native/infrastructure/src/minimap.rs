use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
};

fn take<const N: usize>(data: &mut &[u8]) -> Option<[u8; N]> {
    let (head, rest) = data.split_at_checked(N)?;
    *data = rest;
    head.try_into().ok()
}
fn name<'a>(data: &mut &'a [u8]) -> Option<&'a [u8]> {
    let n = data.iter().position(|&b| b == 0)?;
    let (s, rest) = data.split_at(n);
    *data = &rest[1..];
    Some(s)
}

// VPK v2 directory: extension -> folder -> filename -> 18-byte entry.
fn find(mut tree: &[u8]) -> Option<(u16, u32, u32)> {
    loop {
        let ext = name(&mut tree)?;
        if ext.is_empty() {
            return None;
        }
        loop {
            let folder = name(&mut tree)?;
            if folder.is_empty() {
                break;
            }
            loop {
                let file = name(&mut tree)?;
                if file.is_empty() {
                    break;
                }
                take::<4>(&mut tree)?;
                let preload = u16::from_le_bytes(take(&mut tree)?);
                let archive = u16::from_le_bytes(take(&mut tree)?);
                let offset = u32::from_le_bytes(take(&mut tree)?);
                let length = u32::from_le_bytes(take(&mut tree)?);
                if take::<2>(&mut tree)? != [255, 255] {
                    return None;
                }
                if ext == b"vtex_c"
                    && folder == b"materials/overviews"
                    && file == b"dota_psd"
                    && preload == 0
                {
                    return Some((archive, offset, length));
                }
                tree = tree.get(preload as usize..)?;
            }
        }
    }
}

fn pixels(mut resource: &[u8]) -> Option<Vec<u8>> {
    let size = u32::from_le_bytes(take(&mut resource)?) as usize;
    take::<4>(&mut resource)?;
    let table = u32::from_le_bytes(take(&mut resource)?) as usize;
    let count = u32::from_le_bytes(take(&mut resource)?);
    let (header, image) = resource.split_at_checked(size.checked_sub(16)?)?;
    let mut blocks = header.get(table.checked_sub(8)?..)?;
    for _ in 0..count {
        let tag = take::<4>(&mut blocks)?;
        let base = blocks;
        let offset = u32::from_le_bytes(take(&mut blocks)?) as usize;
        take::<4>(&mut blocks)?;
        if tag == *b"DATA" {
            // 1024 x 1024 x 1, BGRA8888, one mip. GPUI consumes BGRA.
            if base.get(offset..)?.get(20..28)? == [0, 4, 0, 4, 1, 0, 28, 1]
                && image.len() == 1024 * 1024 * 4
            {
                return Some(image.to_vec());
            }
        }
    }
    None
}

pub fn minimap() -> Option<Vec<u8>> {
    let cfg = super::config::locate().ok()?;
    let root = cfg.parent()?.parent()?;
    let mut index = File::open(root.join("pak01_dir.vpk")).ok()?;
    let mut header = [0; 28];
    index.read_exact(&mut header).ok()?;
    if header[..8] != [0x34, 0x12, 0xaa, 0x55, 2, 0, 0, 0] {
        return None;
    }
    let n = u32::from_le_bytes(header[8..12].try_into().ok()?);
    if n > 64 * 1024 * 1024 {
        return None;
    }
    let mut tree = vec![0; n as usize];
    index.read_exact(&mut tree).ok()?;
    let (archive, offset, length) = find(&tree)?;
    if length > 8 * 1024 * 1024 {
        return None;
    }
    let mut file = File::open(root.join(format!("pak01_{archive:03}.vpk"))).ok()?;
    file.seek(SeekFrom::Start(offset.into())).ok()?;
    let mut data = vec![0; length as usize];
    file.read_exact(&mut data).ok()?;
    pixels(&data)
}

#[test]
#[ignore = "requires local Dota installation"]
fn installed_map() {
    assert_eq!(minimap().unwrap().len(), 4194304);
}
