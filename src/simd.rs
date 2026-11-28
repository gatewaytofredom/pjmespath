#[inline]
pub fn scan_identifier_len(bytes: &[u8]) -> usize {
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx2") {
            // SAFETY: Runtime cpuid check confirmed AVX2 is available.
            return unsafe { scan_identifier_len_avx2(bytes) };
        }
        // SAFETY: SSE2 is baseline on all x86_64 targets.
        unsafe { scan_identifier_len_sse2(bytes) }
    }
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: NEON is baseline on all aarch64 targets.
        return unsafe { scan_identifier_len_neon(bytes) };
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        scan_identifier_len_scalar(bytes)
    }
}

#[inline]
pub fn skip_whitespace_len(bytes: &[u8]) -> usize {
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx2") {
            // SAFETY: Runtime cpuid check confirmed AVX2 is available.
            return unsafe { skip_whitespace_len_avx2(bytes) };
        }
        // SAFETY: SSE2 is baseline on all x86_64 targets.
        unsafe { skip_whitespace_len_sse2(bytes) }
    }
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: NEON is baseline on all aarch64 targets.
        return unsafe { skip_whitespace_len_neon(bytes) };
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        skip_whitespace_len_scalar(bytes)
    }
}

#[inline]
pub fn find_quote_or_escape(bytes: &[u8], quote: u8) -> usize {
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx2") {
            // SAFETY: Runtime cpuid check confirmed AVX2 is available.
            return unsafe { find_quote_or_escape_avx2(bytes, quote) };
        }
        // SAFETY: SSE2 is baseline on all x86_64 targets.
        unsafe { find_quote_or_escape_sse2(bytes, quote) }
    }
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: NEON is baseline on all aarch64 targets.
        return unsafe { find_quote_or_escape_neon(bytes, quote) };
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        find_quote_or_escape_scalar(bytes, quote)
    }
}

#[inline]
pub fn scan_digits_len(bytes: &[u8]) -> usize {
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx2") {
            // SAFETY: Runtime cpuid check confirmed AVX2 is available.
            return unsafe { scan_digits_len_avx2(bytes) };
        }
        // SAFETY: SSE2 is baseline on all x86_64 targets.
        unsafe { scan_digits_len_sse2(bytes) }
    }
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: NEON is baseline on all aarch64 targets.
        return unsafe { scan_digits_len_neon(bytes) };
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        scan_digits_len_scalar(bytes)
    }
}

#[inline]
pub fn scan_identifier_len_scalar(bytes: &[u8]) -> usize {
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_alphanumeric() || b == b'_' {
            i += 1;
        } else {
            break;
        }
    }
    i
}

#[inline]
pub fn skip_whitespace_len_scalar(bytes: &[u8]) -> usize {
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | b'\n' | b'\r' => i += 1,
            _ => break,
        }
    }
    i
}

#[inline]
pub fn find_quote_or_escape_scalar(bytes: &[u8], quote: u8) -> usize {
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == quote || b == b'\\' {
            return i;
        }
        i += 1;
    }
    bytes.len()
}

#[inline]
pub fn scan_digits_len_scalar(bytes: &[u8]) -> usize {
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            i += 1;
        } else {
            break;
        }
    }
    i
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn scan_identifier_len_avx2(bytes: &[u8]) -> usize {
    use std::arch::x86_64::*;

    let mut i = 0;
    let len = bytes.len();
    let d_lo = _mm256_set1_epi8((b'0' - 1) as i8);
    let d_hi = _mm256_set1_epi8((b'9' + 1) as i8);
    let u_lo = _mm256_set1_epi8((b'A' - 1) as i8);
    let u_hi = _mm256_set1_epi8((b'Z' + 1) as i8);
    let l_lo = _mm256_set1_epi8((b'a' - 1) as i8);
    let l_hi = _mm256_set1_epi8((b'z' + 1) as i8);
    let under = _mm256_set1_epi8(b'_' as i8);

    while i + 32 <= len {
        // SAFETY: i + 32 <= len guarantees 32 readable bytes.
        let v = unsafe { _mm256_loadu_si256(bytes.as_ptr().add(i).cast::<__m256i>()) };
        let is_digit = _mm256_and_si256(_mm256_cmpgt_epi8(v, d_lo), _mm256_cmpgt_epi8(d_hi, v));
        let is_upper = _mm256_and_si256(_mm256_cmpgt_epi8(v, u_lo), _mm256_cmpgt_epi8(u_hi, v));
        let is_lower = _mm256_and_si256(_mm256_cmpgt_epi8(v, l_lo), _mm256_cmpgt_epi8(l_hi, v));
        let is_under = _mm256_cmpeq_epi8(v, under);
        let valid = _mm256_or_si256(
            _mm256_or_si256(is_digit, is_upper),
            _mm256_or_si256(is_lower, is_under),
        );
        let mask = _mm256_movemask_epi8(valid) as u32;
        if mask != u32::MAX {
            return i + (!mask).trailing_zeros() as usize;
        }
        i += 32;
    }

    i + scan_identifier_len_scalar(&bytes[i..])
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse2")]
unsafe fn scan_identifier_len_sse2(bytes: &[u8]) -> usize {
    use std::arch::x86_64::*;

    let mut i = 0;
    let len = bytes.len();
    let d_lo = _mm_set1_epi8((b'0' - 1) as i8);
    let d_hi = _mm_set1_epi8((b'9' + 1) as i8);
    let u_lo = _mm_set1_epi8((b'A' - 1) as i8);
    let u_hi = _mm_set1_epi8((b'Z' + 1) as i8);
    let l_lo = _mm_set1_epi8((b'a' - 1) as i8);
    let l_hi = _mm_set1_epi8((b'z' + 1) as i8);
    let under = _mm_set1_epi8(b'_' as i8);

    while i + 16 <= len {
        // SAFETY: i + 16 <= len guarantees 16 readable bytes.
        let v = unsafe { _mm_loadu_si128(bytes.as_ptr().add(i).cast::<__m128i>()) };
        let is_digit = _mm_and_si128(_mm_cmpgt_epi8(v, d_lo), _mm_cmpgt_epi8(d_hi, v));
        let is_upper = _mm_and_si128(_mm_cmpgt_epi8(v, u_lo), _mm_cmpgt_epi8(u_hi, v));
        let is_lower = _mm_and_si128(_mm_cmpgt_epi8(v, l_lo), _mm_cmpgt_epi8(l_hi, v));
        let is_under = _mm_cmpeq_epi8(v, under);
        let valid = _mm_or_si128(
            _mm_or_si128(is_digit, is_upper),
            _mm_or_si128(is_lower, is_under),
        );
        let mask = (_mm_movemask_epi8(valid) as u32) & 0xFFFF;
        if mask != 0xFFFF {
            return i + ((!mask) & 0xFFFF).trailing_zeros() as usize;
        }
        i += 16;
    }

    i + scan_identifier_len_scalar(&bytes[i..])
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn skip_whitespace_len_avx2(bytes: &[u8]) -> usize {
    use std::arch::x86_64::*;

    let mut i = 0;
    let len = bytes.len();
    let sp = _mm256_set1_epi8(b' ' as i8);
    let tab = _mm256_set1_epi8(b'\t' as i8);
    let nl = _mm256_set1_epi8(b'\n' as i8);
    let cr = _mm256_set1_epi8(b'\r' as i8);

    while i + 32 <= len {
        // SAFETY: i + 32 <= len guarantees 32 readable bytes.
        let v = unsafe { _mm256_loadu_si256(bytes.as_ptr().add(i).cast::<__m256i>()) };
        let ws = _mm256_or_si256(
            _mm256_or_si256(_mm256_cmpeq_epi8(v, sp), _mm256_cmpeq_epi8(v, tab)),
            _mm256_or_si256(_mm256_cmpeq_epi8(v, nl), _mm256_cmpeq_epi8(v, cr)),
        );
        let mask = _mm256_movemask_epi8(ws) as u32;
        if mask != u32::MAX {
            return i + (!mask).trailing_zeros() as usize;
        }
        i += 32;
    }

    i + skip_whitespace_len_scalar(&bytes[i..])
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse2")]
unsafe fn skip_whitespace_len_sse2(bytes: &[u8]) -> usize {
    use std::arch::x86_64::*;

    let mut i = 0;
    let len = bytes.len();
    let sp = _mm_set1_epi8(b' ' as i8);
    let tab = _mm_set1_epi8(b'\t' as i8);
    let nl = _mm_set1_epi8(b'\n' as i8);
    let cr = _mm_set1_epi8(b'\r' as i8);

    while i + 16 <= len {
        // SAFETY: i + 16 <= len guarantees 16 readable bytes.
        let v = unsafe { _mm_loadu_si128(bytes.as_ptr().add(i).cast::<__m128i>()) };
        let ws = _mm_or_si128(
            _mm_or_si128(_mm_cmpeq_epi8(v, sp), _mm_cmpeq_epi8(v, tab)),
            _mm_or_si128(_mm_cmpeq_epi8(v, nl), _mm_cmpeq_epi8(v, cr)),
        );
        let mask = (_mm_movemask_epi8(ws) as u32) & 0xFFFF;
        if mask != 0xFFFF {
            return i + ((!mask) & 0xFFFF).trailing_zeros() as usize;
        }
        i += 16;
    }

    i + skip_whitespace_len_scalar(&bytes[i..])
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn find_quote_or_escape_avx2(bytes: &[u8], quote: u8) -> usize {
    use std::arch::x86_64::*;

    let mut i = 0;
    let len = bytes.len();
    let q = _mm256_set1_epi8(quote as i8);
    let esc = _mm256_set1_epi8(b'\\' as i8);

    while i + 32 <= len {
        // SAFETY: i + 32 <= len guarantees 32 readable bytes.
        let v = unsafe { _mm256_loadu_si256(bytes.as_ptr().add(i).cast::<__m256i>()) };
        let hit = _mm256_or_si256(_mm256_cmpeq_epi8(v, q), _mm256_cmpeq_epi8(v, esc));
        let mask = _mm256_movemask_epi8(hit) as u32;
        if mask != 0 {
            return i + mask.trailing_zeros() as usize;
        }
        i += 32;
    }

    i + find_quote_or_escape_scalar(&bytes[i..], quote)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse2")]
unsafe fn find_quote_or_escape_sse2(bytes: &[u8], quote: u8) -> usize {
    use std::arch::x86_64::*;

    let mut i = 0;
    let len = bytes.len();
    let q = _mm_set1_epi8(quote as i8);
    let esc = _mm_set1_epi8(b'\\' as i8);

    while i + 16 <= len {
        // SAFETY: i + 16 <= len guarantees 16 readable bytes.
        let v = unsafe { _mm_loadu_si128(bytes.as_ptr().add(i).cast::<__m128i>()) };
        let hit = _mm_or_si128(_mm_cmpeq_epi8(v, q), _mm_cmpeq_epi8(v, esc));
        let mask = (_mm_movemask_epi8(hit) as u32) & 0xFFFF;
        if mask != 0 {
            return i + mask.trailing_zeros() as usize;
        }
        i += 16;
    }

    i + find_quote_or_escape_scalar(&bytes[i..], quote)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn scan_digits_len_avx2(bytes: &[u8]) -> usize {
    use std::arch::x86_64::*;

    let mut i = 0;
    let len = bytes.len();
    let d_lo = _mm256_set1_epi8((b'0' - 1) as i8);
    let d_hi = _mm256_set1_epi8((b'9' + 1) as i8);

    while i + 32 <= len {
        // SAFETY: i + 32 <= len guarantees 32 readable bytes.
        let v = unsafe { _mm256_loadu_si256(bytes.as_ptr().add(i).cast::<__m256i>()) };
        let is_digit = _mm256_and_si256(_mm256_cmpgt_epi8(v, d_lo), _mm256_cmpgt_epi8(d_hi, v));
        let mask = _mm256_movemask_epi8(is_digit) as u32;
        if mask != u32::MAX {
            return i + (!mask).trailing_zeros() as usize;
        }
        i += 32;
    }

    i + scan_digits_len_scalar(&bytes[i..])
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse2")]
unsafe fn scan_digits_len_sse2(bytes: &[u8]) -> usize {
    use std::arch::x86_64::*;

    let mut i = 0;
    let len = bytes.len();
    let d_lo = _mm_set1_epi8((b'0' - 1) as i8);
    let d_hi = _mm_set1_epi8((b'9' + 1) as i8);

    while i + 16 <= len {
        // SAFETY: i + 16 <= len guarantees 16 readable bytes.
        let v = unsafe { _mm_loadu_si128(bytes.as_ptr().add(i).cast::<__m128i>()) };
        let is_digit = _mm_and_si128(_mm_cmpgt_epi8(v, d_lo), _mm_cmpgt_epi8(d_hi, v));
        let mask = (_mm_movemask_epi8(is_digit) as u32) & 0xFFFF;
        if mask != 0xFFFF {
            return i + ((!mask) & 0xFFFF).trailing_zeros() as usize;
        }
        i += 16;
    }

    i + scan_digits_len_scalar(&bytes[i..])
}

#[cfg(target_arch = "aarch64")]
#[inline]
unsafe fn neon_first_zero(mask: std::arch::aarch64::uint8x16_t) -> Option<usize> {
    use std::arch::aarch64::*;
    let bits = vreinterpretq_u64_u8(vshrq_n_u8(mask, 7));
    let lo = vgetq_lane_u64(bits, 0);
    if lo != 0x0101_0101_0101_0101 {
        let diff = lo ^ 0x0101_0101_0101_0101;
        return Some((diff.trailing_zeros() / 8) as usize);
    }
    let hi = vgetq_lane_u64(bits, 1);
    if hi != 0x0101_0101_0101_0101 {
        let diff = hi ^ 0x0101_0101_0101_0101;
        return Some(8 + (diff.trailing_zeros() / 8) as usize);
    }
    None
}

#[cfg(target_arch = "aarch64")]
#[inline]
unsafe fn neon_first_nonzero(mask: std::arch::aarch64::uint8x16_t) -> Option<usize> {
    use std::arch::aarch64::*;
    let bits = vreinterpretq_u64_u8(vshrq_n_u8(mask, 7));
    let lo = vgetq_lane_u64(bits, 0);
    if lo != 0 {
        return Some((lo.trailing_zeros() / 8) as usize);
    }
    let hi = vgetq_lane_u64(bits, 1);
    if hi != 0 {
        return Some(8 + (hi.trailing_zeros() / 8) as usize);
    }
    None
}

#[cfg(target_arch = "aarch64")]
unsafe fn scan_identifier_len_neon(bytes: &[u8]) -> usize {
    use std::arch::aarch64::*;
    let mut i = 0;
    let len = bytes.len();
    let d_lo = vdupq_n_u8(b'0');
    let d_hi = vdupq_n_u8(b'9');
    let u_lo = vdupq_n_u8(b'A');
    let u_hi = vdupq_n_u8(b'Z');
    let l_lo = vdupq_n_u8(b'a');
    let l_hi = vdupq_n_u8(b'z');
    let under = vdupq_n_u8(b'_');

    while i + 16 <= len {
        // SAFETY: i + 16 <= len guarantees 16 readable bytes.
        let v = unsafe { vld1q_u8(bytes.as_ptr().add(i)) };
        let is_digit = vandq_u8(vcgeq_u8(v, d_lo), vcleq_u8(v, d_hi));
        let is_upper = vandq_u8(vcgeq_u8(v, u_lo), vcleq_u8(v, u_hi));
        let is_lower = vandq_u8(vcgeq_u8(v, l_lo), vcleq_u8(v, l_hi));
        let is_under = vceqq_u8(v, under);
        let valid = vorrq_u8(vorrq_u8(is_digit, is_upper), vorrq_u8(is_lower, is_under));
        // SAFETY: valid has 0xFF or 0x00 per lane.
        if let Some(off) = unsafe { neon_first_zero(valid) } {
            return i + off;
        }
        i += 16;
    }

    i + scan_identifier_len_scalar(&bytes[i..])
}

#[cfg(target_arch = "aarch64")]
unsafe fn skip_whitespace_len_neon(bytes: &[u8]) -> usize {
    use std::arch::aarch64::*;
    let mut i = 0;
    let len = bytes.len();
    let sp = vdupq_n_u8(b' ');
    let tab = vdupq_n_u8(b'\t');
    let nl = vdupq_n_u8(b'\n');
    let cr = vdupq_n_u8(b'\r');

    while i + 16 <= len {
        // SAFETY: i + 16 <= len guarantees 16 readable bytes.
        let v = unsafe { vld1q_u8(bytes.as_ptr().add(i)) };
        let ws = vorrq_u8(
            vorrq_u8(vceqq_u8(v, sp), vceqq_u8(v, tab)),
            vorrq_u8(vceqq_u8(v, nl), vceqq_u8(v, cr)),
        );
        // SAFETY: ws has 0xFF or 0x00 per lane.
        if let Some(off) = unsafe { neon_first_zero(ws) } {
            return i + off;
        }
        i += 16;
    }

    i + skip_whitespace_len_scalar(&bytes[i..])
}

#[cfg(target_arch = "aarch64")]
unsafe fn find_quote_or_escape_neon(bytes: &[u8], quote: u8) -> usize {
    use std::arch::aarch64::*;
    let mut i = 0;
    let len = bytes.len();
    let q = vdupq_n_u8(quote);
    let esc = vdupq_n_u8(b'\\');

    while i + 16 <= len {
        // SAFETY: i + 16 <= len guarantees 16 readable bytes.
        let v = unsafe { vld1q_u8(bytes.as_ptr().add(i)) };
        let hit = vorrq_u8(vceqq_u8(v, q), vceqq_u8(v, esc));
        // SAFETY: hit has 0xFF or 0x00 per lane.
        if let Some(off) = unsafe { neon_first_nonzero(hit) } {
            return i + off;
        }
        i += 16;
    }

    i + find_quote_or_escape_scalar(&bytes[i..], quote)
}

#[cfg(target_arch = "aarch64")]
unsafe fn scan_digits_len_neon(bytes: &[u8]) -> usize {
    use std::arch::aarch64::*;
    let mut i = 0;
    let len = bytes.len();
    let d_lo = vdupq_n_u8(b'0');
    let d_hi = vdupq_n_u8(b'9');

    while i + 16 <= len {
        // SAFETY: i + 16 <= len guarantees 16 readable bytes.
        let v = unsafe { vld1q_u8(bytes.as_ptr().add(i)) };
        let is_digit = vandq_u8(vcgeq_u8(v, d_lo), vcleq_u8(v, d_hi));
        // SAFETY: is_digit has 0xFF or 0x00 per lane.
        if let Some(off) = unsafe { neon_first_zero(is_digit) } {
            return i + off;
        }
        i += 16;
    }

    i + scan_digits_len_scalar(&bytes[i..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simd_alignment_identifier() {
        let mut buf = [b'a'; 200];
        for align in 0..32 {
            for len in 0..128 {
                let slice = &mut buf[align..align + len];
                slice.fill(b'a');
                assert_eq!(
                    scan_identifier_len(slice),
                    scan_identifier_len_scalar(slice)
                );
                for pos in 0..len {
                    for &bad in &[b'.', b'[', b' ', b'-', 0x00, 0x7F, 0x80, 0xFF] {
                        slice[pos] = bad;
                        assert_eq!(
                            scan_identifier_len(slice),
                            scan_identifier_len_scalar(slice),
                            "align={align} len={len} pos={pos} bad={bad:#x}"
                        );
                    }
                    slice[pos] = b'Z';
                    if pos % 3 == 0 {
                        slice[pos] = b'_';
                    } else if pos % 3 == 1 {
                        slice[pos] = b'5';
                    }
                }
            }
        }
    }

    #[test]
    fn test_simd_alignment_whitespace() {
        let mut buf = [b' '; 200];
        for align in 0..32 {
            for len in 0..128 {
                let slice = &mut buf[align..align + len];
                slice.fill(b' ');
                assert_eq!(
                    skip_whitespace_len(slice),
                    skip_whitespace_len_scalar(slice)
                );
                for pos in 0..len {
                    for &bad in &[b'a', b'0', b'.', 0x00, 0x80, 0xFF] {
                        slice[pos] = bad;
                        assert_eq!(
                            skip_whitespace_len(slice),
                            skip_whitespace_len_scalar(slice),
                            "align={align} len={len} pos={pos} bad={bad:#x}"
                        );
                    }
                    slice[pos] = match pos % 4 {
                        0 => b' ',
                        1 => b'\t',
                        2 => b'\n',
                        _ => b'\r',
                    };
                }
            }
        }
    }

    #[test]
    fn test_simd_alignment_quote_or_escape() {
        let mut buf = [b'x'; 200];
        for align in 0..32 {
            for len in 0..128 {
                let slice = &mut buf[align..align + len];
                slice.fill(b'x');
                assert_eq!(
                    find_quote_or_escape(slice, b'"'),
                    find_quote_or_escape_scalar(slice, b'"')
                );
                for pos in 0..len {
                    for &target in b"\"\\'`" {
                        slice[pos] = target;
                        assert_eq!(
                            find_quote_or_escape(slice, b'"'),
                            find_quote_or_escape_scalar(slice, b'"'),
                            "align={align} len={len} pos={pos} target={target:#x}"
                        );
                        assert_eq!(
                            find_quote_or_escape(slice, b'`'),
                            find_quote_or_escape_scalar(slice, b'`'),
                        );
                    }
                    slice[pos] = b'x';
                }
            }
        }
    }

    #[test]
    fn test_simd_alignment_digits() {
        let mut buf = [b'5'; 200];
        for align in 0..32 {
            for len in 0..128 {
                let slice = &mut buf[align..align + len];
                slice.fill(b'5');
                assert_eq!(scan_digits_len(slice), scan_digits_len_scalar(slice));
                for pos in 0..len {
                    for &bad in &[b'/', b':', b'a', b'-', 0x00, 0x80, 0xFF] {
                        slice[pos] = bad;
                        assert_eq!(
                            scan_digits_len(slice),
                            scan_digits_len_scalar(slice),
                            "align={align} len={len} pos={pos} bad={bad:#x}"
                        );
                    }
                    slice[pos] = b'0' + (pos % 10) as u8;
                }
            }
        }
    }
}
