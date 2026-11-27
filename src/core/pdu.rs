use sha2::{Digest, Sha256};

#[derive(Debug, Clone)]
pub struct DecodedSmsPart {
    pub sender: String,
    pub body: String,
    pub timestamp: String,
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

/// Unpacks GSM 7-bit packed bytes into UTF-8 text.
pub fn decode_gsm7_packed(bytes: &[u8], septet_count: usize, skip_septets: usize) -> String {
    let mut out = String::new();
    let mut bit_pos = 0usize;
    let total_bits = bytes.len() * 8;

    for idx in 0..septet_count {
        if bit_pos + 7 > total_bits {
            break;
        }
        let byte_idx = bit_pos / 8;
        let bit_off = bit_pos % 8;
        let mut val = (bytes[byte_idx] >> bit_off) & 0x7F;
        if bit_off > 1 && byte_idx + 1 < bytes.len() {
            val |= (bytes[byte_idx + 1] << (8 - bit_off)) & 0x7F;
        }
        bit_pos += 7;
        if idx >= skip_septets {
            out.push(val as char);
        }
    }
    out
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

fn decode_semi_octet(bytes: &[u8]) -> String {
    let mut s = String::new();
    for &b in bytes {
        let lo = b & 0x0F;
        let hi = (b >> 4) & 0x0F;
        if lo < 10 {
            s.push((b'0' + lo) as char);
        }
        if hi < 10 {
            s.push((b'0' + hi) as char);
        }
    }
    s
}

/// Decodes a raw SMS-DELIVER PDU hex string (from `AT+CMGL=4`) supporting GSM-7, UCS-2, 8-bit, and UDH multipart.
pub fn decode_sms_deliver_pdu(raw_hex: &str) -> Option<DecodedSmsPart> {
    let bytes = hex::decode(raw_hex.trim()).ok()?;
    if bytes.len() < 12 {
        return None;
    }
    let smsc_len = bytes[0] as usize;
    let mut idx = 1 + smsc_len;
    if idx >= bytes.len() {
        return None;
    }
    let pdu_type = bytes[idx];
    let has_udh = (pdu_type & 0x40) != 0;
    idx += 1;

    let oa_digits = *bytes.get(idx)? as usize;
    idx += 1;
    let oa_toa = *bytes.get(idx)?;
    idx += 1;
    let oa_bytes = (oa_digits + 1) / 2;
    let oa_slice = bytes.get(idx..idx + oa_bytes)?;
    idx += oa_bytes;

    let sender = if (oa_toa & 0x70) == 0x50 {
        // Alphanumeric sender (GSM-7)
        decode_gsm7_packed(oa_slice, (oa_digits * 4) / 7, 0)
    } else {
        let digits = decode_semi_octet(oa_slice);
        if (oa_toa & 0x70) == 0x10 {
            format!("+{digits}")
        } else {
            digits
        }
    };

    let _pid = *bytes.get(idx)?;
    idx += 1;
    let dcs = *bytes.get(idx)?;
    idx += 1;

    let scts = bytes.get(idx..idx + 7)?;
    let ts_raw = decode_semi_octet(scts);
    let timestamp = if ts_raw.len() >= 12 {
        format!(
            "20{}-{}-{} {}:{}",
            &ts_raw[0..2],
            &ts_raw[2..4],
            &ts_raw[4..6],
            &ts_raw[6..8],
            &ts_raw[8..10]
        )
    } else {
        "now".into()
    };
    idx += 7;

    let udl = *bytes.get(idx)? as usize;
    idx += 1;
    let ud = bytes.get(idx..)?;

    let mut ref_num = None;
    let mut total_parts = 1u8;
    let mut part_num = 1u8;
    let mut udh_byte_len = 0usize;

    if has_udh && !ud.is_empty() {
        let udhl = ud[0] as usize;
        udh_byte_len = (1 + udhl).min(ud.len());
        let mut u = 1usize;
        while u + 2 <= udh_byte_len {
            let iei = ud[u];
            let iedl = ud[u + 1] as usize;
            if iei == 0x00 && iedl == 3 && u + 5 <= udh_byte_len {
                ref_num = Some(ud[u + 2] as u16);
                total_parts = ud[u + 3];
                part_num = ud[u + 4];
            } else if iei == 0x08 && iedl == 4 && u + 6 <= udh_byte_len {
                ref_num = Some(u16::from_be_bytes([ud[u + 2], ud[u + 3]]));
                total_parts = ud[u + 4];
                part_num = ud[u + 5];
            }
            u += 2 + iedl;
        }
    }

    let body = match dcs & 0x0C {
        0x08 => {
            // UCS-2
            let payload = ud.get(udh_byte_len..).unwrap_or(&[]);
            decode_ucs2_hex(&hex::encode(payload))
        }
        0x04 => {
            // 8-bit data
            let payload = ud.get(udh_byte_len..).unwrap_or(&[]);
            String::from_utf8_lossy(payload).to_string()
        }
        _ => {
            // GSM-7
            let skip = if udh_byte_len > 0 {
                (udh_byte_len * 8 + 6) / 7
            } else {
                0
            };
            decode_gsm7_packed(ud, udl, skip)
        }
    };

    Some(DecodedSmsPart {
        sender,
        body,
        timestamp,
        ref_num,
        total_parts,
        part_num,
        pdu_hash: hash_pdu(raw_hex),
    })
}

/// Encodes an outbound SMS-SUBMIT UCS-2 PDU (`AT+CMGS=<tpdu_len>`). Returns `(tpdu_byte_len, pdu_hex)`.
pub fn encode_sms_submit_ucs2(recipient: &str, text: &str, status_report: bool) -> (usize, String) {
    let clean: String = recipient.chars().filter(|c| c.is_ascii_digit()).collect();
    let is_intl = recipient.trim().starts_with('+');
    let toa: u8 = if is_intl { 0x91 } else { 0x81 };

    let mut padded = clean.clone();
    if padded.len() % 2 == 1 {
        padded.push('F');
    }
    let mut da_swapped = String::new();
    let chars: Vec<char> = padded.chars().collect();
    for pair in chars.chunks_exact(2) {
        da_swapped.push(pair[1]);
        da_swapped.push(pair[0]);
    }

    let first_octet: u8 = if status_report { 0x31 } else { 0x11 };
    let ucs2_hex = encode_ucs2_hex(text);
    let udl = (ucs2_hex.len() / 2).min(140);
    let ucs2_clipped = &ucs2_hex[..udl * 2];

    let tpdu = format!(
        "{:02X}00{:02X}{:02X}{}0008AA{:02X}{}",
        first_octet,
        clean.len(),
        toa,
        da_swapped,
        udl,
        ucs2_clipped
    );
    let tpdu_len = tpdu.len() / 2;
    let full_pdu = format!("00{tpdu}");
    (tpdu_len, full_pdu)
}

/// Merges multipart UDH SMS fragments into a single assembled message body.
pub fn merge_multipart(mut parts: Vec<DecodedSmsPart>) -> String {
    parts.sort_by_key(|p| p.part_num);
    parts.into_iter().map(|p| p.body).collect::<Vec<_>>().join("")
}
