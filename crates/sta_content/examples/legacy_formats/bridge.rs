//! Local streaming interface to tools/data_inventory.py. No temporary extraction.
//! Lines are JSON. Only archive members have a following frame of exactly
//! "length" bytes. The parser request channel accepts [logical_path, length]
//! followed by the bytes to probe. The caller owns the content-addressed cache.

use crate::{FORMATS, inspect::inspect};
use serde_json::{Value, json};
use sta_content::{
    Profile,
    profile::{a2fo_module_selected, mount_install},
    strings::decode_text,
};
use sta_vfs::{
    Source, Vfs,
    mods::Ini,
    sta::{Kind, StaArchive},
    zfs::Zfs,
};
use std::{
    collections::BTreeSet,
    error::Error,
    ffi::{OsStr, OsString},
    io::{self, BufRead, BufWriter, IsTerminal, Write},
    path::Path,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const MAX_DOCUMENT: usize = 128 * 1024 * 1024;

pub fn run(mode: &OsStr, mut args: impl Iterator<Item = OsString>) -> Result<()> {
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    if mode == "--inspect" {
        probes(io::stdin().lock(), &mut out)?;
    } else {
        let root = args.next().ok_or("expected a file or install directory")?;
        if mode == "--archive" {
            if stdout.is_terminal() {
                return Err("archive frames require a pipe to the local inventory".into());
            }
            archive(Path::new(&root), &mut out)?;
        } else {
            let name = args.next().unwrap_or_default();
            let name = name.to_str().ok_or("invalid mod name")?;
            let modules = args.filter_map(|m| m.into_string().ok()).collect();
            mount(Path::new(&root), name, modules, &mut out)?;
        }
    }
    Ok(out.flush()?)
}

fn emit(out: &mut impl Write, value: &Value) -> Result<()> {
    serde_json::to_writer(&mut *out, value)?;
    Ok(out.write_all(b"\n")?)
}

fn probes(mut input: impl BufRead, out: &mut impl Write) -> Result<()> {
    let mut line = String::new();
    let mut bytes = Vec::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let (path, length): (String, usize) = serde_json::from_str(&line)?;
        if length > MAX_DOCUMENT {
            return Err("oversized document in reader channel".into());
        }
        bytes.resize(length, 0);
        input.read_exact(&mut bytes)?;
        let ext = extension(&path);
        serde_json::to_writer(&mut *out, &inspect(&path, &ext, &bytes))?;
        out.write_all(b"\n")?;
        out.flush()?;
    }
}

fn extension(path: &str) -> String {
    path.rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default()
}

fn inventoried(path: &str) -> bool {
    let ext = extension(path);
    FORMATS.contains(&ext.as_str())
        || matches!(ext.as_str(), "drl" | "list" | "mdf" | "prf" | "sol")
}

fn member(
    out: &mut impl Write,
    index: usize,
    name: &str,
    size: u64,
    read: impl FnOnce() -> Result<Vec<u8>>,
) -> Result<()> {
    if !inventoried(name) {
        return Ok(());
    }
    let mut header = json!({"index": index, "name": name, "size": size});
    let result = if size > MAX_DOCUMENT as u64 {
        Err("archive member exceeds the reader limit".into())
    } else {
        read()
    };
    match result {
        Ok(bytes) => {
            header["length"] = json!(bytes.len());
            emit(out, &header)?;
            out.write_all(&bytes)?;
        }
        Err(e) => {
            header["error"] = json!(e.to_string());
            emit(out, &header)?;
        }
    }
    Ok(())
}

fn archive(path: &Path, out: &mut impl Write) -> Result<()> {
    match extension(&path.to_string_lossy()).as_str() {
        "fpq" => {
            let archive = sta_fpq::Fpq::open(path)?;
            emit(
                out,
                &json!({"container":"fpq","version":archive.version(),"entries":archive.len()}),
            )?;
            for i in 0..archive.len() {
                match archive.path(i) {
                    Ok(name) => member(out, i, &name, archive.entry(i).size.into(), || {
                        Ok(archive.read(i)?)
                    })?,
                    Err(e) => emit(out, &json!({"index":i,"error":e.to_string()}))?,
                }
            }
        }
        "zfs" => {
            let archive = Zfs::open(path)?;
            emit(out, &json!({"container":"zfs","entries":archive.len()}))?;
            for i in 0..archive.len() {
                let entry = archive.entry(i);
                member(out, i, &entry.name, entry.size.into(), || {
                    Ok(archive.read(i)?)
                })?;
            }
        }
        "sta" => {
            let archive = StaArchive::open(path)?;
            emit(
                out,
                &json!({"container":"sta","version":archive.version(),"entries":archive.len()}),
            )?;
            for (i, entry) in archive.entries().iter().enumerate() {
                if entry.kind == Kind::Whiteout {
                    emit(out, &json!({"index":i,"name":entry.path,"whiteout":true}))?;
                } else {
                    member(out, i, &entry.path, entry.size, || Ok(archive.read(i)?))?;
                }
            }
        }
        _ => return Err("expected an FPQ, ZFS or STA archive".into()),
    }
    Ok(())
}

fn entry(source: &Source) -> Option<usize> {
    match source {
        Source::Packed { entry, .. } | Source::Sta { entry, .. } | Source::Zfs { entry, .. } => {
            Some(*entry)
        }
        Source::Loose(_) | Source::Whiteout => None,
    }
}

fn metadata(vfs: &Vfs, modules: &mut BTreeSet<String>) -> Result<Vec<Value>> {
    let layers = vfs.provenance("info.ini").layers;
    let mut settings = Vec::new();
    for (origin, (_, source)) in layers.iter().zip(vfs.resolve_all("info.ini")) {
        let ini = Ini::parse(&decode_text(&vfs.read_from(origin.layer, source)?));
        let declared = ini.section("modules");
        for (_, value) in declared {
            let value = value.trim().to_ascii_lowercase();
            let bare = value.strip_suffix(".dll").unwrap_or(&value).trim();
            if !bare.is_empty()
                && bare
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                modules.insert(bare.to_owned());
            }
        }
        let mut record = json!({"layer": origin.layer, "modules": declared});
        for key in [
            "name",
            "version",
            "parentmod",
            "standalone",
            "ignoreparentmaps",
            "assetversion",
            "profile",
            "settingsdirectory",
            "defaultgamespeed",
        ] {
            if let Some(value) = ini.get("mod", key) {
                record[key] = json!(value);
            }
        }
        settings.push(record);
    }
    Ok(settings)
}

fn mount(
    root: &Path,
    name: &str,
    mut modules: BTreeSet<String>,
    out: &mut impl Write,
) -> Result<()> {
    let (vfs, profile) = mount_install(root, (!name.is_empty()).then_some(name))?;
    let source = Profile::detect_with_source(&vfs);
    let info = metadata(&vfs, &mut modules)?;
    let (index, duplicate_warnings) = sta_content::OdfIndex::build(&vfs);
    let selected = modules
        .into_iter()
        .filter(|m| a2fo_module_selected(&vfs, m))
        .collect::<Vec<_>>();
    let mut layers = Vec::new();
    for layer in vfs.layers() {
        let containers: Vec<_> = layer
            .archives
            .iter()
            .map(|a| &a.0)
            .chain(layer.zfs.iter().map(|a| &a.0))
            .chain(layer.sta.iter().map(|a| &a.0))
            .collect();
        layers.push(json!({"name":layer.name,"root":layer.root,"archives":containers}));
    }
    emit(
        out,
        &json!({
            "profile":profile.name(), "detection":format!("{:?}",source.step),
            "detail":source.detail, "packages_version":source.fleetops_version,
            "warnings":source.warnings.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "layers":layers, "info":info, "selected_modules":selected,
            "odf_warnings": duplicate_warnings.len(),
        }),
    )?;
    // resolve_all stops at a whiteout. The physical archive pass also sees
    // masked lower entries and same-layer copies that the VFS cannot return.
    for path in vfs.list("") {
        if !inventoried(&path) {
            emit(out, &json!({"asset":path}))?;
            continue;
        }
        // A winning virtual path is not necessarily the winning ODF. Resolve
        // by stem as well, preserving self-include order across different paths.
        let versions = if path.ends_with(".odf") || path.ends_with(".list") {
            index.versions(&path)
        } else {
            Vec::new()
        };
        let provenance = vfs.provenance(&path);
        let origins = provenance
            .layers
            .iter()
            .zip(vfs.resolve_all(&path))
            .map(|(origin, (_, source))| {
                let version = versions
                    .iter()
                    .position(|v| v.layer == origin.layer && v.path == path);
                (&origin.file, entry(source), origin.layer, version)
            })
            .collect::<Vec<_>>();
        emit(
            out,
            &json!({"path":path, "origins":origins, "hidden_by":provenance.hidden_by}),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_vfs::{sta_write, zfs};
    use std::fs;

    #[test]
    fn archive_frames_keep_original_indices_and_do_not_extract_to_members() {
        let root =
            std::env::temp_dir().join(format!("sta64-archive-inspection-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let payload = b"Name = example\r\n".to_vec();
        let fpq = sta_fpq::write::write(
            2,
            &[
                ("ignore.tga".into(), vec![0]),
                ("data.OdF".into(), payload.clone()),
            ],
            sta_fpq::write::Compression::None,
        )
        .unwrap();
        let sta = sta_write::pack(
            vec![
                ("a.odf".into(), sta_write::Content::Whiteout),
                ("b.ODF".into(), sta_write::Content::Data(payload.clone())),
            ],
            sta_write::Compression::None,
        )
        .unwrap();
        let zfs = zfs::write(
            &[zfs::ZfsFile {
                name: "data.ODF".into(),
                data: payload.clone(),
                time: 0,
            }],
            0,
        )
        .unwrap();
        for (name, bytes) in [("one.FPQ", fpq), ("two.sta", sta), ("three.zfs", zfs)] {
            let path = root.join(name);
            fs::write(&path, bytes).unwrap();
            let mut buffer = Vec::new();
            archive(&path, &mut buffer).unwrap();
            let mut stream = &buffer[..];
            let json_line = |s: &mut &[u8]| {
                let mut line = String::new();
                s.read_line(&mut line).unwrap();
                serde_json::from_str::<Value>(&line).unwrap()
            };
            let meta = json_line(&mut stream);
            if name == "two.sta" {
                assert_eq!(json_line(&mut stream)["whiteout"], true);
            }
            let member = json_line(&mut stream);
            assert!(member["index"].as_u64().unwrap() < meta["entries"].as_u64().unwrap());
            assert_eq!(member["length"], payload.len());
            assert_eq!(stream, payload);
        }
        assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
        fs::remove_dir_all(root).unwrap();
    }
}
