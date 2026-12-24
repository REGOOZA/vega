//! Tam ekran oyunun görüntüsünü ekran kartından alır (DXGI masaüstü kopyası, OBS'nin de kullandığı yol).
//! Oyunun sürecine dokunmaz.
use windows::core::{Interface, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

/// m: ekranın masaüstündeki yeri. at: resmin (genişliği w) içindeki yeri.
pub unsafe fn copy(m: RECT, px: &mut [u32], w: i32, at: RECT) -> Result<()> {
    let f: IDXGIFactory1 = CreateDXGIFactory1()?;
    for i in 0.. {
        let ad = f.EnumAdapters1(i)?;
        for j in 0.. {
            let Ok(o) = ad.EnumOutputs(j) else { break };
            if o.GetDesc()?.DesktopCoordinates == m { return from_output(&ad, &o.cast()?, px, w, at); }
        }
    }
    Err(E_FAIL.into())
}
unsafe fn from_output(ad: &IDXGIAdapter1, o: &IDXGIOutput1, px: &mut [u32], w: i32, at: RECT) -> Result<()> {
    let (mut dev, mut ctx) = (None, None);
    D3D11CreateDevice(ad, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
    let (dev, ctx): (ID3D11Device, ID3D11DeviceContext) = (dev.unwrap(), ctx.unwrap());
    let dup = o.DuplicateOutput(&dev)?;
    // İlk kare boş gelebilir; gerçekten çizilmiş bir kare beklenir.
    let t = std::time::Instant::now();
    loop {
        let (mut info, mut res) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
        dup.AcquireNextFrame(250, &mut info, &mut res)?;
        if info.LastPresentTime == 0 && t.elapsed().as_millis() < 250 { dup.ReleaseFrame()?; continue; }
        let tex: ID3D11Texture2D = res.unwrap().cast()?;
        let mut d = D3D11_TEXTURE2D_DESC::default(); tex.GetDesc(&mut d);
        let (cw, ch) = ((at.right - at.left) as usize, (at.bottom - at.top) as usize);
        if d.Format != DXGI_FORMAT_B8G8R8A8_UNORM || (d.Width as usize, d.Height as usize) != (cw, ch) { return Err(E_NOTIMPL.into()); }
        d.Usage = D3D11_USAGE_STAGING; d.BindFlags = 0; d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32; d.MiscFlags = 0;
        let mut st = None; dev.CreateTexture2D(&d, None, Some(&mut st))?; let st = st.unwrap();
        ctx.CopyResource(&st, &tex);
        let mut mp = D3D11_MAPPED_SUBRESOURCE::default(); ctx.Map(&st, 0, D3D11_MAP_READ, 0, Some(&mut mp))?;
        for y in 0..ch {
            let s = std::slice::from_raw_parts((mp.pData as *const u8).add(y * mp.RowPitch as usize) as *const u32, cw);
            let k = (at.top as usize + y) * w as usize + at.left as usize;
            px[k..k + cw].copy_from_slice(s);
        }
        ctx.Unmap(&st, 0);
        let _ = dup.ReleaseFrame();
        return Ok(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;
    use windows::Win32::UI::Shell::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    /// Gerçek tam ekran (exclusive) turuncu bir "oyun" açıp iki yöntemi karşılaştırır. Ekranı 2 sn kaplar:
    /// cargo test -- --ignored tam_ekran
    #[test] #[ignore] fn tam_ekran_oyun() { unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        assert!(SHQueryUserNotificationState().unwrap() != QUNS_RUNNING_D3D_FULL_SCREEN, "şu an gerçek bir oyun açık");
        let (cx, cy) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let h = CreateWindowExW(WS_EX_TOPMOST, w!("STATIC"), w!("Vega deneme"), WS_POPUP | WS_VISIBLE, 0, 0, cx, cy, None, None, None, None).unwrap();
        let _ = SetForegroundWindow(h);
        let sd = DXGI_SWAP_CHAIN_DESC { BufferDesc: DXGI_MODE_DESC { Width: cx as u32, Height: cy as u32, Format: DXGI_FORMAT_B8G8R8A8_UNORM, ..Default::default() }, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 1, OutputWindow: h, Windowed: true.into(), SwapEffect: DXGI_SWAP_EFFECT_DISCARD, Flags: 0 };
        let (mut sw, mut dev, mut ctx) = (None, None, None);
        D3D11CreateDeviceAndSwapChain(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), Default::default(), None, D3D11_SDK_VERSION, Some(&sd), Some(&mut sw), Some(&mut dev), None, Some(&mut ctx)).unwrap();
        let (sw, dev, ctx) = (sw.unwrap(), dev.unwrap(), ctx.unwrap());
        let full = sw.SetFullscreenState(true, None);
        let _ = sw.ResizeBuffers(0, 0, 0, DXGI_FORMAT_UNKNOWN, Default::default());
        let bb: ID3D11Texture2D = sw.GetBuffer(0).unwrap();
        let mut rt = None; dev.CreateRenderTargetView(&bb, None, Some(&mut rt)).unwrap(); let rt = rt.unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)); let s2 = stop.clone();
        let th = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(700));
            let m = RECT { left: 0, top: 0, right: cx, bottom: cy };
            let mut px = vec![0u32; (cx * cy) as usize];
            let t = std::time::Instant::now(); let r = copy(m, &mut px, cx, m); let ms = t.elapsed().as_millis();
            use windows::Win32::Graphics::Gdi::*;
            let dc = GetDC(None); let old = GetPixel(dc, cx / 2, cy / 2).0; ReleaseDC(None, dc);
            let st = SHQueryUserNotificationState().unwrap().0;
            s2.store(true, std::sync::atomic::Ordering::Relaxed);
            (r.is_ok(), px[(cy / 2 * cx + cx / 2) as usize] & 0xFFFFFF, old, st, ms)
        });
        let t = std::time::Instant::now();
        while !stop.load(std::sync::atomic::Ordering::Relaxed) && t.elapsed().as_secs() < 3 {
            ctx.ClearRenderTargetView(&rt, &[1.0, 0.5, 0.0, 1.0]); let _ = sw.Present(1, DXGI_PRESENT(0));
            let mut m = MSG::default(); while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
        }
        let (ok, new, old, st, ms) = th.join().unwrap();
        let _ = sw.SetFullscreenState(false, None); let _ = DestroyWindow(h);
        println!("tam ekran: {}, durum {st} (3 = oyun), yeni yol: {ok} #{new:06X} {ms} ms, eski yol (BGR): {old:08X}", full.is_ok());
        assert!(ok && (new >> 16) > 250 && (new & 0xFF) < 5);
    } }
}
