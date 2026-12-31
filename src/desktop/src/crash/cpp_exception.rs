//! Reads the type and text of a thrown C++ object from a 64-bit MSVC exception record.
//! Every address goes through `read`, which refuses bad ones, so a damaged record is harmless.

/// The code MSVC raises for every C++ `throw`; Rust panics use it too.
pub const CODE: u32 = 0xE06D_7363;

const MAX_TYPES: u32 = 8;
const MAX_TEXT: usize = 256;
const STD_EXCEPTION: &str = ".?AVexception@std@@";

fn u32_at(read: &impl Fn(usize, usize) -> Option<Vec<u8>>, address: usize) -> Option<u32> {
    let bytes = read(address, 4)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

fn address_at(read: &impl Fn(usize, usize) -> Option<Vec<u8>>, address: usize) -> Option<usize> {
    let bytes = read(address, 8)?;
    usize::try_from(u64::from_le_bytes(bytes.try_into().ok()?)).ok()
}

fn text_at(read: &impl Fn(usize, usize) -> Option<Vec<u8>>, address: usize) -> String {
    let bytes: Vec<u8> = (0..MAX_TEXT)
        .map_while(|index| read(address.checked_add(index)?, 1)?.first().copied())
        .take_while(|byte| *byte != 0)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The names an object can be caught as, most derived first.
fn type_names(
    read: &impl Fn(usize, usize) -> Option<Vec<u8>>,
    throw_info: usize,
    image: usize,
) -> Option<Vec<String>> {
    let at = |offset: u32| image.checked_add(offset as usize);
    let list = at(u32_at(read, throw_info.checked_add(12)?)?)?;
    let count = u32_at(read, list)?.min(MAX_TYPES);
    let names = (1..=count as usize)
        .map_while(|index| {
            let catchable = at(u32_at(read, list.checked_add(4 * index)?)?)?;
            let descriptor = at(u32_at(read, catchable.checked_add(4)?)?)?;
            Some(text_at(read, descriptor.checked_add(16)?))
        })
        .collect();
    Some(names)
}

/// `parameters` are the exception record's: a magic number, the object, its throw information
/// and the base of the module that threw it.
pub fn describe(
    parameters: &[usize],
    read: impl Fn(usize, usize) -> Option<Vec<u8>>,
) -> Option<String> {
    let &[_, object, throw_info, image, ..] = parameters else {
        return None;
    };
    let names = type_names(&read, throw_info, image)?;
    let words: Vec<String> = (0..4)
        .map_while(|index| address_at(&read, object.checked_add(8 * index)?))
        .map(|word| format!("{word:#x}"))
        .collect();
    let what = names
        .iter()
        .any(|name| name == STD_EXCEPTION)
        .then(|| address_at(&read, object.checked_add(8)?))
        .flatten()
        .map(|text| text_at(&read, text))
        .filter(|text| !text.is_empty())
        .map(|text| format!(", saying {text:?}"))
        .unwrap_or_default();
    Some(format!(
        "{}{what}, object [{}]",
        names.join(" < "),
        words.join(" ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const IMAGE: usize = 0x1000;

    fn put(memory: &mut [u8], offset: usize, bytes: &[u8]) {
        memory[offset..offset + bytes.len()].copy_from_slice(bytes);
    }

    fn runtime_error() -> Vec<u8> {
        let mut memory = vec![0; 0x400];
        put(&mut memory, 0x10 + 12, &0x40_u32.to_le_bytes());
        put(&mut memory, 0x40, &2_u32.to_le_bytes());
        put(&mut memory, 0x44, &0x60_u32.to_le_bytes());
        put(&mut memory, 0x48, &0x80_u32.to_le_bytes());
        put(&mut memory, 0x64, &0x100_u32.to_le_bytes());
        put(&mut memory, 0x84, &0x140_u32.to_le_bytes());
        put(&mut memory, 0x110, b".?AVruntime_error@std@@\0");
        put(&mut memory, 0x150, b".?AVexception@std@@\0");
        put(&mut memory, 0x208, &0x1300_u64.to_le_bytes());
        put(&mut memory, 0x300, b"device lost\0");
        memory
    }

    fn reader(memory: Vec<u8>) -> impl Fn(usize, usize) -> Option<Vec<u8>> {
        move |address, length| {
            let start = address.checked_sub(IMAGE)?;
            Some(memory.get(start..start.checked_add(length)?)?.to_vec())
        }
    }

    #[test]
    fn a_standard_exception_gives_its_types_and_text() {
        let described = describe(
            &[0x1993_0520, IMAGE + 0x200, IMAGE + 0x10, IMAGE],
            reader(runtime_error()),
        );
        assert_eq!(
            described.as_deref(),
            Some(
                ".?AVruntime_error@std@@ < .?AVexception@std@@, saying \"device lost\", \
                 object [0x0 0x1300 0x0 0x0]"
            )
        );
    }

    #[test]
    fn a_damaged_record_is_not_described() {
        let memory = reader(runtime_error());
        assert_eq!(describe(&[], &memory), None);
        assert_eq!(
            describe(&[0, 0, usize::MAX, usize::MAX], &memory),
            None,
            "addresses that overflow or cannot be read are refused"
        );
    }
}
