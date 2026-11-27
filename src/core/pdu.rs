use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataCoding {
    Gsm7,
    EightBit,
    Ucs2,
}

#[derive(Debug, Clone)]
pub struct DecodedSmsPart {
    pub sender: String,
    pub body: String,
    pub ref_num: Option<u16>,
    pub total_parts: u8,
    pub part_num: u8,
    pub pdu_hash: String,
}

pub fn hash_pdu(raw_pdu: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw_pdu.as_bytes());
    hex::encode(hasher.finalize())
}

/// Packs ASCII/GSM-7 USSD string into 7-bit packed hex for Huawei DCS 15.
pub fn encode_gsm7_packed(input: &str) -> String {
    let bytes: Vec<u8> = input.bytes().map(|b| b & 0x7F).collect();
    let mut out = Vec::new();
    let mut carry_bits: u16 = 0;
    let mut carry_count: u8 = 0;

    for b in bytes {
        carry_bits |= (b as u16) << carry_count;
        carry_count += 7;
        while carry_count >= 8 {
            out.push((carry_bits & 0xFF) as u8);
            carry_bits >>= 8;
            carry_count -= 8;
        }
    }
    if carry_count > 0 {
        out.push((carry_bits & 0xFF) as u8);
    }
    hex::encode_upper(out)
}

/// Encodes Unicode string as UCS-2 big-endian hex (SMS UCS-2 / USSD DCS 72 / SIM AT+CPBW).
pub fn encode_ucs2_hex(input: &str) -> String {
    let mut out = Vec::with_capacity(input.len() * 2);
    for unit in input.encode_utf16() {
        out.push((unit >> 8) as u8);
        out.push((unit & 0xFF) as u8);
    }
    hex::encode_upper(out)
}

/// Decodes UCS-2 big-endian hex string to UTF-8.
pub fn decode_ucs2_hex(hex_str: &str) -> String {
    let Ok(bytes) = hex::decode(hex_str.trim()) else {
        return hex_str.to_string();
    };
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

/// Merges multipart UDH SMS fragments into a single assembled message body.
pub fn merge_multipart(mut parts: Vec<DecodedSmsPart>) -> String {
    parts.sort_by_key(|p| p.part_num);
    parts.into_iter().map(|p| p.body).collect::<Vec<_>>().join("")
}
