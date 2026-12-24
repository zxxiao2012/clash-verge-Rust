//! 配置备份/恢复（zip 打包 verge.yaml / profiles.yaml / dns_config.yaml / profiles/）
use crate::dirs;
use anyhow::{Context, Result};
use std::io::{Read, Write};
use std::path::Path;

const MEMBERS: &[&str] = &["verge.yaml", "profiles.yaml", "dns_config.yaml"];

fn add_file(zip: &mut zip::ZipWriter<std::io::BufWriter<std::fs::File>>, base: &Path, rel: &Path) -> Result<()> {
    let full = base.join(rel);
    if !full.is_file() {
        return Ok(());
    }
    let mut buf = Vec::new();
    std::fs::File::open(&full)?.read_to_end(&mut buf)?;
    let name = rel.to_string_lossy().replace('\\', "/");
    let opts: zip::write::SimpleFileOptions = zip::write::FileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o644)
        .large_file(false);
    zip.start_file(name.as_str(), opts)?;
    zip.write_all(&buf)?;
    Ok(())
}

/// 备份到 zip 文件
pub fn backup_to(path: &Path) -> Result<()> {
    let file = std::fs::File::create(path).with_context(|| format!("创建备份文件 {}", path.display()))?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
    let base = dirs::app_dir();
    for m in MEMBERS {
        add_file(&mut zip, &base, Path::new(m))?;
    }
    // profiles/ 目录
    let pdir = dirs::profiles_dir();
    if pdir.is_dir() {
        let mut entries: Vec<_> = std::fs::read_dir(&pdir)?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        entries.sort();
        for p in entries {
            if let Some(name) = p.file_name() {
                add_file(&mut zip, &base, &Path::new("profiles").join(name))?;
            }
        }
    }
    zip.finish()?;
    Ok(())
}

/// 从 zip 恢复（覆盖现有文件；不删除多余文件）
pub fn restore_from(path: &Path) -> Result<()> {
    let file = std::fs::File::open(path).with_context(|| format!("打开备份文件 {}", path.display()))?;
    let mut archive = zip::ZipArchive::new(file)?;
    let base = dirs::app_dir();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        // 安全：跳过路径穿越
        let Some(enclosed) = entry.enclosed_name() else { continue };
        let out_path = base.join(&enclosed);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path)?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf)?;
        std::fs::write(&out_path, buf)?;
    }
    Ok(())
}
