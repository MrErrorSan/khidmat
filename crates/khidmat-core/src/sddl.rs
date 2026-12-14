//! D5: the ACE that lets the user start, stop, query and read the config of one service without elevation. A bad SDDL can lock the
//! service, so this is plain string work with tests.

/// The rights the user gets: create child (query config, which reading the start type needs), list (query status),
/// read properties (start), write properties (stop), read control (D5, as changed 2026-12-14).
pub const RIGHTS: &str = "CCLCRPWPRC";

/// The access-mask bits of CC, LC, RP, WP and RC.
const NEEDED: u32 = 0x01 | 0x04 | 0x10 | 0x20 | 0x2_0000;

/// `sddl` with `(A;;CCLCRPWPRC;;;<sid>)` added once to its `D:` part; other ACEs and any `S:` part kept. A second call
/// is a no-op. With no `D:` part (a null DACL: everyone already has every right) it is returned as it is, since
/// adding a DACL would take rights away from everyone else.
pub fn grant(sddl: &str, sid: &str) -> String {
    if has_grant(sddl, sid) {
        return sddl.to_string();
    }
    let Some((start, end)) = d_part(sddl) else {
        return sddl.to_string();
    };
    let d = &sddl[start..end];
    if d.contains("NO_ACCESS_CONTROL") {
        return sddl.to_string();
    }
    // After `D:` and its flags (`P`, `AI`, `AR`), before the first ACE or at the end of the D part.
    let at = start + d.find('(').unwrap_or(d.len());
    format!("{}(A;;{RIGHTS};;;{sid}){}", &sddl[..at], &sddl[at..])
}

/// True when `sddl`'s `D:` part already holds an allow ACE for `sid` with at least `RIGHTS`.
pub fn has_grant(sddl: &str, sid: &str) -> bool {
    let Some((start, end)) = d_part(sddl) else {
        return false;
    };
    aces(&sddl[start..end]).any(|ace| {
        let f: Vec<&str> = ace.split(';').collect();
        f.len() >= 6
            && f[0].eq_ignore_ascii_case("A")
            && !f[1].as_bytes().chunks(2).any(|c| c.eq_ignore_ascii_case(b"IO"))
            && f[5].eq_ignore_ascii_case(sid)
            && rights_mask(f[2]) & NEEDED == NEEDED
    })
}

/// The byte range of the `D:` part: from `D:` to the next top-level section (`S:` etc.) or the end.
fn d_part(sddl: &str) -> Option<(usize, usize)> {
    let marks = sections(sddl);
    let i = marks.iter().position(|&(_, c)| c == b'D')?;
    let start = marks[i].0 + 2;
    let end = marks.get(i + 1).map_or(sddl.len(), |m| m.0);
    Some((start, end))
}

/// The positions of the top-level `O:`, `G:`, `D:` and `S:` markers (outside parentheses).
fn sections(sddl: &str) -> Vec<(usize, u8)> {
    let b = sddl.as_bytes();
    let mut depth = 0i32;
    let mut out = Vec::new();
    for i in 0..b.len() {
        match b[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            c @ (b'O' | b'G' | b'D' | b'S') if depth == 0 && b.get(i + 1) == Some(&b':') => out.push((i, c)),
            _ => {}
        }
    }
    out
}

/// The text inside each top-level `( … )` of a D part.
fn aces(d: &str) -> impl Iterator<Item = &str> {
    d.split('(').skip(1).filter_map(|s| s.split(')').next())
}

/// An ACE's rights field (two-letter codes in any order, or a `0x…` mask) → access-mask bits for the five we need.
fn rights_mask(r: &str) -> u32 {
    let r = r.trim();
    if let Some(hex) = r.strip_prefix("0x").or_else(|| r.strip_prefix("0X")) {
        return u32::from_str_radix(hex, 16).unwrap_or(0);
    }
    if let Ok(n) = r.parse::<u32>() {
        return n;
    }
    let mut mask = 0;
    let b = r.as_bytes();
    for code in b.chunks(2) {
        mask |= match code.to_ascii_uppercase().as_slice() {
            b"CC" => 0x01,
            b"RP" => 0x10,
            b"WP" => 0x20,
            b"LC" => 0x04,
            b"RC" => 0x2_0000,
            // Generic all and SERVICE_ALL_ACCESS's key form hold every service right.
            b"GA" | b"KA" | b"FA" => NEEDED,
            _ => 0,
        };
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;

    const SID: &str = "S-1-5-21-1111111111-2222222222-3333333333-1001";
    const ACE: &str = "(A;;CCLCRPWPRC;;;S-1-5-21-1111111111-2222222222-3333333333-1001)";
    const REAL: &str = "D:(A;;CCLCSWRPWPDTLOCRRC;;;SY)(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;CCLCSWLOCRRC;;;IU)(A;;CCLCSWLOCRRC;;;SU)S:(AU;FA;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;WD)";

    #[test]
    fn grant_on_a_real_service_sddl_adds_one_ace_and_keeps_the_rest() {
        let got = grant(REAL, SID);
        let want = format!("D:{ACE}(A;;CCLCSWRPWPDTLOCRRC;;;SY)(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;CCLCSWLOCRRC;;;IU)(A;;CCLCSWLOCRRC;;;SU)S:(AU;FA;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;WD)");
        assert_eq!(got, want);
        assert!(has_grant(&got, SID));
        assert!(!has_grant(REAL, SID));
    }

    #[test]
    fn a_second_grant_is_a_no_op_so_set_up_twice_is_safe() {
        let once = grant(REAL, SID);
        assert_eq!(grant(&once, SID), once);
    }

    #[test]
    fn grant_goes_after_dacl_flags() {
        assert_eq!(grant("D:AI(A;;GA;;;SY)", SID), format!("D:AI{ACE}(A;;GA;;;SY)"));
        assert_eq!(grant("D:PAI(A;;GA;;;SY)", SID), format!("D:PAI{ACE}(A;;GA;;;SY)"));
    }

    #[test]
    fn grant_into_an_empty_dacl_before_the_sacl() {
        assert_eq!(grant("D:S:(AU;FA;GA;;;WD)", SID), format!("D:{ACE}S:(AU;FA;GA;;;WD)"));
        assert_eq!(grant("D:P", SID), format!("D:P{ACE}"));
        assert_eq!(grant("D:", SID), format!("D:{ACE}"));
    }

    #[test]
    fn owner_and_group_parts_are_kept_and_not_mistaken_for_the_dacl() {
        let s = "O:SYG:SYD:(A;;GA;;;SY)S:(AU;FA;GA;;;WD)";
        assert_eq!(grant(s, SID), format!("O:SYG:SYD:{ACE}(A;;GA;;;SY)S:(AU;FA;GA;;;WD)"));
        let s = "O:BAG:DUD:(A;;GA;;;BA)";
        assert_eq!(grant(s, SID), format!("O:BAG:DUD:{ACE}(A;;GA;;;BA)"));
    }

    #[test]
    fn a_null_dacl_is_left_alone_so_no_one_loses_access() {
        assert_eq!(grant("O:SYG:SY", SID), "O:SYG:SY");
        assert_eq!(grant("D:NO_ACCESS_CONTROL", SID), "D:NO_ACCESS_CONTROL");
    }

    #[test]
    fn has_grant_reads_rights_in_any_order_and_as_a_superset() {
        assert!(has_grant(&format!("D:(A;;RCLCWPRPCC;;;{SID})"), SID));
        assert!(has_grant(&format!("D:(A;;CCLCSWRPWPDTLOCRRC;;;{SID})"), SID));
        assert!(has_grant(&format!("D:(A;;GA;;;{SID})"), SID));
        assert!(has_grant(&format!("D:(A;;0x20035;;;{SID})"), SID));
        assert!(has_grant(&format!("D:(A;;cclcrpwprc;;;{})", SID.to_lowercase()), SID));
    }

    #[test]
    fn has_grant_is_false_when_a_right_is_missing_or_it_is_not_an_allow_for_this_sid() {
        assert!(!has_grant(&format!("D:(A;;RPWPLC;;;{SID})"), SID));
        // The ACE before D5's 2026-12-14 change lacks CC: set up adds the full one.
        assert!(!has_grant(&format!("D:(A;;RPWPLCRC;;;{SID})"), SID));
        assert!(!has_grant(&format!("D:(D;;CCLCRPWPRC;;;{SID})"), SID));
        assert!(!has_grant(&format!("D:(A;;CCLCRPWPRC;;;{SID}9)"), SID));
        assert!(!has_grant(&format!("D:(A;IO;CCLCRPWPRC;;;{SID})"), SID));
        // Inheritance flags without IO still apply to the service itself.
        assert!(has_grant(&format!("D:(A;CIOI;CCLCRPWPRC;;;{SID})"), SID));
        // An audit ACE in the SACL doesn't count.
        assert!(!has_grant(&format!("D:(A;;GA;;;SY)S:(AU;FA;CCLCRPWPRC;;;{SID})"), SID));
    }

    #[test]
    fn a_grant_after_a_partial_ace_adds_the_full_one() {
        let s = format!("D:(A;;LC;;;{SID})");
        let got = grant(&s, SID);
        assert_eq!(got, format!("D:{ACE}(A;;LC;;;{SID})"));
        assert!(has_grant(&got, SID));
    }
}
