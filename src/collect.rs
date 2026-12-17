use serde::Deserialize;
use std::marker::PhantomData;

#[derive(Debug, Deserialize)]
pub struct CollectOutput {
    #[serde(default)]
    pub sessions: LuaList<SessionData>,
}

#[derive(Debug, Deserialize)]
pub struct SessionData {
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub active_window_id: String,
    #[serde(default)]
    pub windows: LuaList<WindowData>,
}

#[derive(Debug, Deserialize)]
pub struct WindowData {
    #[serde(default)]
    pub window_id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub focused_block_id: String,
    #[serde(default)]
    pub blocks: LuaList<BlockData>,
}

#[derive(Debug, Deserialize)]
pub struct BlockData {
    #[serde(default)]
    pub block_id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub process: Option<ProcessInfo>,
    #[serde(default)]
    pub program_status: Option<StatusInfo>,
    #[serde(default)]
    pub terminal_title: Option<TerminalTitle>,
}

#[derive(Debug, Deserialize)]
pub struct ProcessInfo {
    #[serde(default)]
    pub foreground: Option<ProcessEntry>,
    #[serde(default)]
    pub ancestors: LuaList<ProcessEntry>,
}

#[derive(Debug, Deserialize)]
pub struct ProcessEntry {
    #[serde(default)]
    pub pid: i64,
    #[serde(default)]
    pub argv0: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub script: String,
    #[serde(default)]
    pub invoked_path: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub cwd: String,
}

#[derive(Debug, Deserialize)]
pub struct StatusInfo {
    #[serde(default)]
    pub records: LuaList<StatusRecord>,
}

#[derive(Debug, Deserialize)]
pub struct StatusRecord {
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub progress: Option<f64>,
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub effective_app: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub msg: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct TerminalTitle {
    #[serde(default)]
    pub title: String,
}

#[derive(Debug)]
pub struct LuaList<T>(pub Vec<T>);

impl<T> Default for LuaList<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> LuaList<T> {
    pub fn as_slice(&self) -> &[T] {
        &self.0
    }
}

impl<'de, T> Deserialize<'de> for LuaList<T>
where
    T: Deserialize<'de>,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct LuaListVisitor<T>(PhantomData<T>);

        impl<'de, T> serde::de::Visitor<'de> for LuaListVisitor<T>
        where
            T: Deserialize<'de>,
        {
            type Value = LuaList<T>;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a JSON array, null, or an empty Lua table")
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(LuaList(Vec::new()))
            }

            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(LuaList(Vec::new()))
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::SeqAccess<'de>,
            {
                let mut out = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(value) = seq.next_element::<T>()? {
                    out.push(value);
                }
                Ok(LuaList(out))
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                if map.next_key::<serde::de::IgnoredAny>()?.is_some() {
                    return Err(serde::de::Error::custom("Lua table is not empty"));
                }
                Ok(LuaList(Vec::new()))
            }
        }

        deserializer.deserialize_any(LuaListVisitor(PhantomData))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lua_list_decodes_empty_lua_table() {
        let output: CollectOutput = serde_json::from_str("{\"sessions\":{}}").unwrap();
        assert!(output.sessions.0.is_empty());
    }

    #[test]
    fn lua_list_decodes_array_and_null() {
        let output: CollectOutput =
            serde_json::from_str("{\"sessions\":[{\"session_id\":\"s1\",\"windows\":null}]}")
                .unwrap();
        assert_eq!(output.sessions.0.len(), 1);
        assert!(output.sessions.0[0].windows.0.is_empty());
    }
}
