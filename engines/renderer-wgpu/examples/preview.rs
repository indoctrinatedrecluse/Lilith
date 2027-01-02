use lilith_r3d::Renderer;
use std::fs::File;
use std::io::Write;
use std::time::Instant;

fn write_bmp(path: &str, bgra: &[u8], w: u32, h: u32) -> std::io::Result<()> {
    let px_bytes = w * h * 4;
    let file_size = 54 + px_bytes;
    let mut f = File::create(path)?;
    f.write_all(b"BM")?;
    f.write_all(&file_size.to_le_bytes())?;
    f.write_all(&0u32.to_le_bytes())?;
    f.write_all(&54u32.to_le_bytes())?;
    f.write_all(&40u32.to_le_bytes())?;
    f.write_all(&w.to_le_bytes())?;
    f.write_all(&(-(h as i32)).to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&32u16.to_le_bytes())?;
    f.write_all(&0u32.to_le_bytes())?;
    f.write_all(&px_bytes.to_le_bytes())?;
    f.write_all(&2835u32.to_le_bytes())?;
    f.write_all(&2835u32.to_le_bytes())?;
    f.write_all(&0u32.to_le_bytes())?;
    f.write_all(&0u32.to_le_bytes())?;
    f.write_all(bgra)?;
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let avatar_arg = args.iter().find(|a| a.parse::<u32>().is_err()).cloned();
    let size: u32 = args.iter().find_map(|a| a.parse::<u32>().ok()).unwrap_or(384);
    let t0 = Instant::now();
    let mut r = Renderer::new(size, size).expect("init wgpu renderer");
    println!("Backend: {} (init in {:?})", r.backend_name(), t0.elapsed());

    let mut buf = vec![0u8; (size * size * 4) as usize];
    std::fs::create_dir_all("d:/Projects/Lilith/build").ok();

    if let Some(path) = avatar_arg {
        let (vertices, joints, animations, morphs) = r.load_avatar(&path).expect("load glTF avatar");
        println!("Avatar: {vertices} vertices, {joints} joints, {animations} animation clips, {morphs} morph targets");
        let t = Instant::now();
        r.render_vampire(0.12, 0.6, 0.0, -0.007, 0.0, 0.10, 1.0, &mut buf).expect("render sleeping glTF avatar");
        write_bmp("d:/Projects/Lilith/build/avatar-sleep.bmp", &buf, size, size).unwrap();
        r.render_vampire(0.54, 1.4, 0.455, -0.018, 0.23, 0.39, 2.5, &mut buf).expect("render stirring glTF avatar");
        write_bmp("d:/Projects/Lilith/build/avatar-mid.bmp", &buf, size, size).unwrap();
        r.render_vampire(1.0, 2.0, 0.88, -0.06, 1.0, 0.55, 3.4, &mut buf).expect("render awake glTF avatar");
        println!("Skinned avatar sleep+mid+awake renders: {:?}", t.elapsed());
        write_bmp("d:/Projects/Lilith/build/avatar-awake.bmp", &buf, size, size).unwrap();
        return;
    }

    let tc = Instant::now();
    r.render_chalice(0.45, 0.72, 0.85, 0.35, 1.4, &mut buf).expect("chalice");
    println!("Chalice render+readback ({}x{}): {:?}", size, size, tc.elapsed());
    write_bmp("d:/Projects/Lilith/build/m2-preview-chalice.bmp", &buf, size, size).unwrap();

    let tv0 = Instant::now();
    r.render_vampire(0.12, 0.6, 0.0, -0.007, 0.0, 0.10, 1.0, &mut buf).expect("vampire sleep");
    println!("Vampire sleep render+readback: {:?}", tv0.elapsed());
    write_bmp("d:/Projects/Lilith/build/m2-preview-vampire-sleep.bmp", &buf, size, size).unwrap();

    let tv1 = Instant::now();
    r.render_vampire(1.0, 2.0, 0.88, -0.06, 1.0, 0.55, 3.4, &mut buf).expect("vampire awake");
    println!("Vampire awake render+readback: {:?}", tv1.elapsed());
    write_bmp("d:/Projects/Lilith/build/m2-preview-vampire-awake.bmp", &buf, size, size).unwrap();
}
