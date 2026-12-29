use crate::serial::{SerialError, SerialHandle};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;

const SMS_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SmsMessage {
    pub index: u32,
    pub indices: Vec<u32>,
    pub status: u8,
    pub sender: String,
    pub timestamp: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ConcatInfo {
    reference: u16,
    total: u8,
    seq: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DecodedPdu {
    sender: String,
    timestamp: String,
    text: String,
    concat: Option<ConcatInfo>,
}

fn hex_to_bytes(hex: &str) -> Option<Vec<u8>> {
    let clean = hex.trim();
    if clean.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    for i in (0..clean.len()).step_by(2) {
        out.push(u8::from_str_radix(&clean[i..i + 2], 16).ok()?);
    }
    Some(out)
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02X}"));
    }
    s
}

fn decode_semi_octet(bytes: &[u8]) -> String {
    let mut s = String::new();
    for &b in bytes {
        let low = b & 0x0F;
        let high = (b >> 4) & 0x0F;
        if low <= 9 {
            s.push((b'0' + low) as char);
        }
        if high <= 9 {
            s.push((b'0' + high) as char);
        }
    }
    s
}

fn encode_semi_octet(digits: &str) -> Vec<u8> {
    let chars: Vec<u8> = digits.bytes().filter(|b| b.is_ascii_digit()).collect();
    let mut out = Vec::with_capacity((chars.len() + 1) / 2);
    let mut i = 0;
    while i < chars.len() {
        let low = chars[i] - b'0';
        let high = if i + 1 < chars.len() {
            chars[i + 1] - b'0'
        } else {
            0x0F
        };
        out.push((high << 4) | low);
        i += 2;
    }
    out
}

fn decode_timestamp(bytes: &[u8]) -> String {
    if bytes.len() < 7 {
        return String::new();
    }
    let dec = |b: u8| -> u8 { (b & 0x0F) * 10 + ((b >> 4) & 0x0F) };
    let yy = dec(bytes[0]);
    let mm = dec(bytes[1]);
    let dd = dec(bytes[2]);
    let hh = dec(bytes[3]);
    let mi = dec(bytes[4]);
    let ss = dec(bytes[5]);
    let tz_raw = bytes[6];
    let tz_sign = if (tz_raw & 0x08) != 0 { '-' } else { '+' };
    let tz_quarters = (tz_raw & 0x07) * 10 + ((tz_raw >> 4) & 0x0F);
    let tz_hours = tz_quarters / 4;
    let tz_mins = (tz_quarters % 4) * 15;
    format!("20{yy:02}-{mm:02}-{dd:02} {hh:02}:{mi:02}:{ss:02}{tz_sign}{tz_hours:02}:{tz_mins:02}")
}

fn decode_gsm7(data: &[u8], septet_count: usize, skip_septets: usize) -> String {
    let mut out = String::new();
    let total_bits = data.len() * 8;
    for i in skip_septets..septet_count {
        let bit_pos = i * 7;
        if bit_pos + 7 > total_bits {
            break;
        }
        let byte_idx = bit_pos / 8;
        let bit_off = bit_pos % 8;
        let mut val = (data[byte_idx] >> bit_off) & 0x7F;
        if bit_off > 1 && byte_idx + 1 < data.len() {
            val |= (data[byte_idx + 1] << (8 - bit_off)) & 0x7F;
        }
        let ch = match val {
            0x00 => '@',
            0x0A => '\n',
            0x0D => '\r',
            0x11 => '_',
            0x20..=0x7E => val as char,
            _ => '?',
        };
        out.push(ch);
    }
    out
}

fn encode_gsm7(text: &str) -> Vec<u8> {
    let septets: Vec<u8> = text
        .bytes()
        .map(|b| match b {
            b'@' => 0x00,
            b'\n' => 0x0A,
            b'\r' => 0x0D,
            0x20..=0x7E => b,
            _ => b'?',
        })
        .collect();

    let out_len = (septets.len() * 7 + 7) / 8;
    let mut out = vec![0u8; out_len];
    for (i, &s) in septets.iter().enumerate() {
        let bit_pos = i * 7;
        let byte_idx = bit_pos / 8;
        let bit_off = bit_pos % 8;
        out[byte_idx] |= s << bit_off;
        if bit_off > 1 && byte_idx + 1 < out.len() {
            out[byte_idx + 1] |= s >> (8 - bit_off);
        }
    }
    out
}

fn decode_ucs2(data: &[u8]) -> String {
    let mut units = Vec::with_capacity(data.len() / 2);
    for chunk in data.chunks_exact(2) {
        units.push(u16::from_be_bytes([chunk[0], chunk[1]]));
    }
    String::from_utf16_lossy(&units)
}

fn parse_udh(ud: &[u8]) -> (usize, Option<ConcatInfo>) {
    if ud.is_empty() {
        return (0, None);
    }
    let udhl = ud[0] as usize;
    let header_bytes = 1 + udhl;
    if header_bytes > ud.len() {
        return (0, None);
    }
    let mut pos = 1;
    let mut concat = None;
    while pos + 2 <= header_bytes {
        let iei = ud[pos];
        let iedl = ud[pos + 1] as usize;
        pos += 2;
        if pos + iedl > header_bytes {
            break;
        }
        if iei == 0x00 && iedl == 3 {
            concat = Some(ConcatInfo {
                reference: ud[pos] as u16,
                total: ud[pos + 1],
                seq: ud[pos + 2],
            });
        } else if iei == 0x08 && iedl == 4 {
            concat = Some(ConcatInfo {
                reference: u16::from_be_bytes([ud[pos], ud[pos + 1]]),
                total: ud[pos + 2],
                seq: ud[pos + 3],
            });
        }
        pos += iedl;
    }
    (header_bytes, concat)
}

/// Decode a DELIVER SMS PDU hex string into sender, timestamp, text, and optional concat info.
#[cfg(test)]
pub fn decode_pdu(hex: &str) -> Option<SmsMessage> {
    let decoded = decode_pdu_inner(hex)?;
    Some(SmsMessage {
        index: 0,
        indices: Vec::new(),
        status: 0,
        sender: decoded.sender,
        timestamp: decoded.timestamp,
        text: decoded.text,
    })
}

fn decode_pdu_inner(hex: &str) -> Option<DecodedPdu> {
    let bytes = hex_to_bytes(hex)?;
    let mut pos = 0;

    // SMSC header length
    let smsc_len = *bytes.get(pos)? as usize;
    pos += 1 + smsc_len;

    // TP-MTI / flags
    let first_octet = *bytes.get(pos)?;
    pos += 1;
    let has_udh = (first_octet & 0x40) != 0;

    // Originating address
    let addr_digits = *bytes.get(pos)? as usize;
    pos += 1;
    let addr_type = *bytes.get(pos)?;
    pos += 1;
    let addr_bytes_len = (addr_digits + 1) / 2;
    let addr_bytes = bytes.get(pos..pos + addr_bytes_len)?;
    pos += addr_bytes_len;

    let sender = if (addr_type & 0x70) == 0x50 {
        // Alphanumeric GSM-7 sender
        let septets = (addr_digits * 4) / 7;
        decode_gsm7(addr_bytes, septets, 0)
    } else {
        let mut digits = decode_semi_octet(addr_bytes);
        if (addr_type & 0x70) == 0x10 && !digits.is_empty() {
            digits.insert(0, '+');
        }
        digits
    };

    // PID + DCS
    let _pid = *bytes.get(pos)?;
    pos += 1;
    let dcs = *bytes.get(pos)?;
    pos += 1;

    // SCTS (7 bytes)
    let ts_bytes = bytes.get(pos..pos + 7)?;
    let timestamp = decode_timestamp(ts_bytes);
    pos += 7;

    // UDL + UD
    let udl = *bytes.get(pos)? as usize;
    pos += 1;
    let ud = bytes.get(pos..)?;

    let (ud_offset, concat) = if has_udh { parse_udh(ud) } else { (0, None) };

    // Determine encoding from DCS bits 2..3 (general data coding)
    let alphabet = (dcs >> 2) & 0x03;
    let text = match alphabet {
        2 => {
            // UCS-2 (16-bit UTF-16BE)
            let payload = ud.get(ud_offset..).unwrap_or(&[]);
            decode_ucs2(payload)
        }
        1 => {
            // 8-bit binary data
            let payload = ud.get(ud_offset..).unwrap_or(&[]);
            String::from_utf8_lossy(payload).into_owned()
        }
        _ => {
            // GSM 7-bit default alphabet
            let skip_septets = if has_udh && ud_offset > 0 {
                (ud_offset * 8 + 6) / 7
            } else {
                0
            };
            decode_gsm7(ud, udl, skip_septets)
        }
    };

    Some(DecodedPdu {
        sender,
        timestamp,
        text,
        concat,
    })
}

/// Encode a single SMS-SUBMIT PDU (no SMSC prefix, `00` = use modem default).
/// Uses UCS-2 (UTF-16BE) automatically if `text` contains non-ASCII characters.
/// Returns `(pdu_hex, tpdu_length_bytes)` for `AT+CMGS=<tpdu_len>`.
pub fn encode_submit_pdu(recipient: &str, text: &str) -> Result<(String, usize), String> {
    let trimmed_to = recipient.trim();
    let digits: String = trimmed_to
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return Err("recipient phone number is empty".to_string());
    }
    if text.is_empty() {
        return Err("SMS text cannot be empty".to_string());
    }

    let is_intl = trimmed_to.starts_with('+');
    let toa = if is_intl { 0x91 } else { 0x81 };

    let mut tpdu = Vec::new();
    tpdu.push(0x11); // SMS-SUBMIT, relative VP
    tpdu.push(0x00); // TP-MR
    tpdu.push(digits.len() as u8);
    tpdu.push(toa);
    tpdu.extend_from_slice(&encode_semi_octet(&digits));
    tpdu.push(0x00); // TP-PID

    if text.is_ascii() {
        let char_count = text.len();
        if char_count > 160 {
            return Err("ASCII SMS text exceeds 160 characters".to_string());
        }
        tpdu.push(0x00); // DCS: GSM 7-bit
        tpdu.push(0xA7); // VP: 24 hours
        tpdu.push(char_count as u8);
        tpdu.extend_from_slice(&encode_gsm7(text));
    } else {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let byte_len = utf16.len() * 2;
        if byte_len > 140 {
            return Err("Unicode SMS text exceeds 70 UCS-2 characters".to_string());
        }
        tpdu.push(0x08); // DCS: UCS-2
        tpdu.push(0xA7); // VP: 24 hours
        tpdu.push(byte_len as u8);
        for u in utf16 {
            tpdu.extend_from_slice(&u.to_be_bytes());
        }
    }

    let tpdu_len = tpdu.len();
    let mut full = Vec::with_capacity(1 + tpdu_len);
    full.push(0x00); // Use default SMSC
    full.extend_from_slice(&tpdu);
    Ok((bytes_to_hex(&full), tpdu_len))
}

/// Parse `AT+CMGL=4` output and merge concatenated multipart messages.
pub fn parse_cmgl(body: &str) -> Vec<SmsMessage> {
    let mut singles = Vec::new();
    let mut parts: BTreeMap<(String, u16), Vec<(u8, u32, u8, String, String)>> = BTreeMap::new();

    let lines: Vec<&str> = body.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some(rest) = line.strip_prefix("+CMGL:") {
            let fields: Vec<&str> = rest.split(',').map(str::trim).collect();
            let index = fields.first().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            let status = fields.get(1).and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
            if let Some(pdu_hex) = lines.get(i + 1) {
                if let Some(decoded) = decode_pdu_inner(pdu_hex) {
                    if let Some(c) = decoded.concat {
                        parts
                            .entry((decoded.sender.clone(), c.reference))
                            .or_default()
                            .push((c.seq, index, status, decoded.timestamp, decoded.text));
                    } else {
                        singles.push(SmsMessage {
                            index,
                            indices: vec![index],
                            status,
                            sender: decoded.sender,
                            timestamp: decoded.timestamp,
                            text: decoded.text,
                        });
                    }
                }
                i += 2;
                continue;
            }
        }
        i += 1;
    }

    for ((sender, _ref_id), mut group) in parts {
        group.sort_by_key(|item| item.0);
        let first_idx = group[0].1;
        let first_status = group[0].2;
        let timestamp = group[0].3.clone();
        let indices = group.iter().map(|item| item.1).collect();
        let text = group.iter().map(|item| item.4.as_str()).collect::<String>();
        singles.push(SmsMessage {
            index: first_idx,
            indices,
            status: first_status,
            sender,
            timestamp,
            text,
        });
    }

    singles.sort_by(|a, b| b.timestamp.cmp(&a.timestamp).then_with(|| b.index.cmp(&a.index)));
    singles
}

pub fn list_sms(serial: &SerialHandle) -> Result<Vec<SmsMessage>, SerialError> {
    let _ = serial.send_at("AT+CMGF=0", Duration::from_secs(2));
    // Ensure we read from module storage (ME), where messages persist across SIM swaps.
    let _ = serial.send_at("AT+CPMS=\"ME\",\"ME\",\"ME\"", Duration::from_secs(2));
    let body = serial.send_at("AT+CMGL=4", SMS_TIMEOUT)?;
    Ok(parse_cmgl(&body))
}

pub fn send_sms(serial: &SerialHandle, to: &str, text: &str) -> Result<(), SerialError> {
    let (pdu_hex, tpdu_len) =
        encode_submit_pdu(to, text).map_err(SerialError::ModemError)?;
    serial.send_at("AT+CMGF=0", Duration::from_secs(2))?;
    serial.send_sms_pdu(tpdu_len, &pdu_hex, SMS_TIMEOUT)?;
    Ok(())
}

pub fn delete_sms(serial: &SerialHandle, index: u32) -> Result<(), SerialError> {
    serial.send_at(format!("AT+CMGD={index}"), Duration::from_secs(3))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_ucs2_chinese_pdu() {
        // SMSC len 0, first_octet 04, sender "10086" (5 digits, 0x81),
        // PID 00, DCS 08 (UCS-2), timestamp 26-12-29 12:00:00+08:00, text "你好" (4F60 597D)
        let pdu = "000405810180F6000862219221000023044F60597D";
        let msg = decode_pdu(pdu).unwrap();
        assert_eq!(msg.sender, "10086");
        assert_eq!(msg.timestamp, "2026-12-29 12:00:00+08:00");
        assert_eq!(msg.text, "你好");
    }

    #[test]
    fn test_gsm7_roundtrip() {
        let text = "Hello RM520N!";
        let packed = encode_gsm7(text);
        let decoded = decode_gsm7(&packed, text.len(), 0);
        assert_eq!(decoded, text);
    }

    #[test]
    fn test_encode_submit_pdu_ascii_and_unicode() {
        let (ascii_hex, ascii_len) = encode_submit_pdu("+8613800138000", "Hello").unwrap();
        assert!(ascii_hex.starts_with("001100"));
        assert!(ascii_len > 0);

        let (uni_hex, uni_len) = encode_submit_pdu("10086", "你好").unwrap();
        assert!(uni_hex.starts_with("001100"));
        assert!(uni_hex.contains("4F60597D"));
        assert!(uni_len > 0);
    }

    #[test]
    fn test_parse_cmgl() {
        let body = "\
+CMGL: 0,1,,21
000405810180F6000862219221000023044F60597D";
        let list = parse_cmgl(body);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].index, 0);
        assert_eq!(list[0].sender, "10086");
        assert_eq!(list[0].text, "你好");
    }
}
