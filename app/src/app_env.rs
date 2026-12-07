// SPDX-License-Identifier: AGPL-3.0-or-later

use std::{env, ffi::OsString};

pub(crate) fn var_os(name: &str) -> Option<OsString> {
    env::var_os(name).or_else(|| {
        let suffix = name.strip_prefix("MATCRAFT_")?;
        env::var_os(format!("MATHCRAFT_{suffix}"))
    })
}

pub(crate) fn var(name: &str) -> Result<String, env::VarError> {
    var_os(name)
        .ok_or(env::VarError::NotPresent)?
        .into_string()
        .map_err(env::VarError::NotUnicode)
}
