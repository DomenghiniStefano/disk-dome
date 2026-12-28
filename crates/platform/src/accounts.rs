//! The account names of the owners' SIDs (`docs/screens.md` § 4.6 Owners, § 4.9 Owner column, § 6.6 owner filter),
//! looked up by the interface with the user's own rights (`LookupAccountSidW`). The SIDs come from the scan
//! (`diskdome_core::Tree::owner_sid`).

/// An account's names: «stefa», and «DELLDOMENGHINI\stefa» for the tooltip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountName {
    pub short: String,
    /// The domain or computer, a backslash and the name; the name alone when Windows gives no domain.
    pub full: String,
}

/// The names of the account `sid` (its bytes as Windows stores them); `None` for bytes that are not one whole SID, or
/// an account Windows no longer knows (a deleted user).
///
/// May block for seconds: a domain account is asked of the domain controller over the network. Call it from a worker,
/// never the interface's thread, and keep the answer per `OwnerId` (a scan has a few dozen owners).
#[cfg(windows)]
pub fn name_of(sid: &[u8]) -> Option<AccountName> {
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Security::{IsValidSid, LookupAccountSidW, SID_NAME_USE};

    if !diskdome_core::is_sid(sid) {
        return None;
    }
    // A SID's sub-authorities are `u32`s: a copy in `u32`s keeps them aligned.
    let mut aligned = vec![0u32; sid.len().div_ceil(size_of::<u32>())];
    for (word, bytes) in aligned.iter_mut().zip(sid.chunks(size_of::<u32>())) {
        let mut b = [0u8; size_of::<u32>()];
        b[..bytes.len()].copy_from_slice(bytes);
        *word = u32::from_ne_bytes(b);
    }
    let psid = aligned.as_mut_ptr().cast();
    // SAFETY: `psid` points to the whole SID checked above, alive until the end of the function.
    if unsafe { IsValidSid(psid) } == 0 {
        return None;
    }
    let (mut name_len, mut domain_len) = (0u32, 0u32);
    let mut kind: SID_NAME_USE = 0;
    // SAFETY: a valid SID; with null buffers the call only writes the lengths it needs, NUL included.
    unsafe {
        LookupAccountSidW(
            null(),
            psid,
            null_mut(),
            &mut name_len,
            null_mut(),
            &mut domain_len,
            &mut kind,
        )
    };
    if name_len == 0 {
        return None;
    }
    let mut name = vec![0u16; name_len as usize];
    let mut domain = vec![0u16; domain_len.max(1) as usize];
    domain_len = domain.len() as u32;
    // SAFETY: the buffers hold the lengths passed with them; on success the lengths become the characters written,
    // NUL excluded.
    let ok = unsafe {
        LookupAccountSidW(
            null(),
            psid,
            name.as_mut_ptr(),
            &mut name_len,
            domain.as_mut_ptr(),
            &mut domain_len,
            &mut kind,
        )
    };
    if ok == 0 {
        return None;
    }
    let text = |units: &[u16], len: u32| {
        String::from_utf16_lossy(&units[..(len as usize).min(units.len())])
    };
    let short = text(&name, name_len);
    let domain = text(&domain, domain_len);
    let full = if domain.is_empty() {
        short.clone()
    } else {
        format!("{domain}\\{short}")
    };
    Some(AccountName { short, full })
}

/// Account names: not looked up on this platform yet.
#[cfg(not(windows))]
pub fn name_of(_sid: &[u8]) -> Option<AccountName> {
    None
}

#[cfg(test)]
mod tests {
    use super::name_of;

    /// SYSTEM, S-1-5-18.
    const SYSTEM: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];

    #[test]
    fn a_well_known_sid_has_a_name_on_windows() {
        let name = name_of(&SYSTEM);
        if cfg!(windows) {
            let name = name.expect("SYSTEM is known everywhere");
            assert!(!name.short.is_empty());
            // «NT AUTHORITY\SYSTEM», in this Windows' language.
            assert!(
                name.full.ends_with(&format!("\\{}", name.short)),
                "{name:?}"
            );
        }
    }

    #[test]
    fn bytes_that_are_no_sid_have_no_name() {
        assert_eq!(name_of(&SYSTEM[..11]), None, "cut short");
        assert_eq!(
            name_of(&[2, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0]),
            None,
            "revision 2"
        );
        assert_eq!(name_of(&[]), None);
    }
}
