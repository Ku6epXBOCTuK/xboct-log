use std::{collections::BTreeMap, fmt::Write as _, fs, path::Path};

pub fn load_rules(dir: &Path) -> BTreeMap<String, String> {
    let mut rules = BTreeMap::new();
    let entries = fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", dir.display()));
    for entry in entries {
        let path = entry.expect("cannot read rule entry").path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        let id = path
            .file_stem()
            .expect("rule file name")
            .to_string_lossy()
            .into_owned();
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
        let flat = text.lines().map(str::trim).collect::<Vec<_>>().join(" ");
        rules.insert(id, flat);
    }
    rules
}

pub fn resolve(text: &str, rules: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{rule:") {
        out.push_str(&rest[..start]);
        let after = &rest[start + "{{rule:".len()..];
        let Some(end) = after.find("}}") else {
            panic!("unclosed rule placeholder");
        };
        let id = &after[..end];
        let body = rules.get(id).unwrap_or_else(|| panic!("unknown rule {id}"));
        out.push_str(body);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

pub fn generate(
    rules: &BTreeMap<String, String>,
    tools_dir: &Path,
    consts: &[(&str, String)],
    out: &Path,
) {
    let mut names = Vec::new();
    let mut bodies = Vec::new();
    let entries = fs::read_dir(tools_dir)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", tools_dir.display()));
    for entry in entries {
        let path = entry.expect("cannot read tool doc entry").path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        let name = path
            .file_stem()
            .expect("tool doc name")
            .to_string_lossy()
            .into_owned();
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
        names.push(name);
        bodies.push(resolve(&text, rules));
    }
    let pairs: Vec<(&str, String)> = names
        .iter()
        .zip(bodies)
        .map(|(name, body)| (name.as_str(), body))
        .collect();
    write_docs(out, &pairs, consts);
}

pub fn write_docs(path: &Path, bodies: &[(&str, String)], consts: &[(&str, String)]) {
    let mut code = String::new();
    for (name, text) in consts {
        writeln!(code, "pub const {name}: &str = {:?};", text.as_str()).unwrap();
    }
    code.push_str("pub const NAMES: &[&str] = &[\n");
    for (name, _) in bodies {
        writeln!(code, "    {:?},", name).unwrap();
    }
    code.push_str("];\n");
    if !bodies.is_empty() {
        code.push_str("pub fn body(name: &str) -> &'static str {\n    match name {\n");
        for (name, text) in bodies {
            writeln!(code, "        {:?} => {:?},", name, text.as_str()).unwrap();
        }
        code.push_str("        _ => panic!(\"unknown tool documentation\"),\n    }\n}\n");
    }
    fs::write(path, code).unwrap_or_else(|error| panic!("cannot write {}: {error}", path.display()));
}
