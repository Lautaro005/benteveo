//! Captura continua en memoria mientras dura la sesión. Nada se escribe en disco.

use crate::desktop::over;
use benteveo_core::{safety::Blocked, types::Rect};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{AnyThread, DefinedClass, define_class, msg_send, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::NSRunningApplication;
use objc2_core_foundation::{CFData, CFDictionary, CFMutableData, CFNumber, CFRetained, CFString, CFType, CGRect};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGDisplayBounds, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo, CGMainDisplayID, CGPreflightScreenCaptureAccess,
    CGRectMakeWithDictionaryRepresentation,
};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVPixelFormatType_32BGRA,
};
use objc2_foundation::{NSArray, NSDictionary, NSError, NSObject, NSObjectProtocol};
use objc2_image_io::{CGImageDestination, kCGImageDestinationImageMaxPixelSize, kCGImageDestinationLossyCompressionQuality};
use objc2_screen_capture_kit::{
    SCContentFilter, SCFrameStatus, SCRunningApplication, SCShareableContent, SCStream, SCStreamConfiguration, SCStreamFrameInfoDirtyRects, SCStreamFrameInfoStatus, SCStreamOutput,
    SCStreamOutputType, SCWindow,
};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};
use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex, mpsc},
    time::{Duration, Instant},
};

fn bundle_of(pid: i32) -> Option<String> {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?.bundleIdentifier().map(|b| b.to_string())
}

struct Frame(CFRetained<CVPixelBuffer>);
// SAFETY: el buffer solo se lee, con su propio bloqueo.
unsafe impl Send for Frame {}

#[derive(Default)]
struct Seen {
    frame: Option<Frame>,
    first: Option<Instant>,
    /// Últimos cambios: cuándo y en qué parte de la pantalla, en puntos.
    changes: VecDeque<(Instant, Rect)>,
    /// Píxeles de la imagen por punto, según el primer cuadro, que siempre viene entero.
    unit: Option<f64>,
    count: u64,
}

#[derive(Default)]
struct Shared {
    seen: Mutex<Seen>,
    news: Condvar,
}

struct OutIvars {
    shared: Arc<Shared>,
    display: Rect,
    scale: f64,
}

define_class!(
    // SAFETY: NSObject no pide nada especial a sus subclases.
    #[unsafe(super(NSObject))]
    #[name = "BenteveoFrames"]
    #[ivars = OutIvars]
    struct Frames;

    unsafe impl NSObjectProtocol for Frames {}

    unsafe impl SCStreamOutput for Frames {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn output(&self, _s: &SCStream, b: &CMSampleBuffer, _t: SCStreamOutputType) {
            let Some(dirty) = changed(b) else { return };
            let Some(img) = (unsafe { b.image_buffer() }) else { return };
            let sh = &self.ivars().shared;
            let mut s = sh.seen.lock().unwrap();
            s.frame = Some(Frame(img));
            let d = self.ivars().display;
            if s.unit.is_none() {
                let wide = dirty.iter().map(|r| r.origin.x + r.size.width).fold(0.0, f64::max);
                s.unit = Some(if wide <= 0.0 {
                    self.ivars().scale
                } else if wide > d.w * 1.1 {
                    wide / d.w
                } else {
                    1.0
                });
            }
            let u = s.unit.unwrap_or(1.0);
            let now = Instant::now();
            // Lo muy chico es el cursor de texto titilando.
            let news = dirty.iter().filter(|r| r.size.width > 8.0 && r.size.height > 4.0).map(|r| Rect { x: d.x + r.origin.x / u, y: d.y + r.origin.y / u, w: r.size.width / u, h: r.size.height / u });
            let n = s.changes.len();
            let news: Vec<Rect> = news.collect();
            s.changes.extend(news.into_iter().map(|r| (now, r)));
            if s.changes.len() > n {
                while s.changes.len() > 256 {
                    s.changes.pop_front();
                }
                s.first.get_or_insert(now);
                s.count += 1;
                sh.news.notify_all();
            }
        }
    }
);

/// Qué partes cambiaron. `None` si el cuadro no trae nada nuevo.
fn changed(b: &CMSampleBuffer) -> Option<Vec<CGRect>> {
    // SAFETY: las claves y los tipos son los que documenta ScreenCaptureKit.
    unsafe {
        let list = b.sample_attachments_array(false)?;
        let list: &objc2_core_foundation::CFArray<CFType> = &*(&*list as *const objc2_core_foundation::CFArray).cast();
        let info = list.get(0)?;
        let info: &NSDictionary<objc2_foundation::NSString, objc2::runtime::AnyObject> = &*(&*info as *const CFType).cast();
        let status = info.objectForKey(SCStreamFrameInfoStatus)?.downcast::<objc2_foundation::NSNumber>().ok()?;
        if status.integerValue() != SCFrameStatus::Complete.0 {
            return None;
        }
        let Some(dirty) = info.objectForKey(SCStreamFrameInfoDirtyRects).and_then(|d| d.downcast::<NSArray>().ok()) else { return Some(vec![]) };
        let all = dirty.iter().filter_map(|d| {
            let d: &CFDictionary = &*Retained::as_ptr(&d).cast();
            let mut r = CGRect::ZERO;
            CGRectMakeWithDictionaryRepresentation(Some(d), &mut r).then_some(r)
        });
        Some(all.collect())
    }
}

struct Live {
    stream: Retained<SCStream>,
    _out: Retained<Frames>,
    display: Rect,
    scale: f64,
    blocked: Blocked,
    /// Procesos que no salen en la imagen: Benteveo y las apps bloqueadas que estaban abiertas.
    out: Vec<i32>,
}
// SAFETY: SCStream se puede usar desde cualquier hilo.
unsafe impl Send for Live {}

#[derive(Default)]
pub struct Eye {
    shared: Arc<Shared>,
    live: Mutex<Option<Live>>,
}

pub fn allowed() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// Texto leído de la imagen, con su lugar en la pantalla.
pub struct Line {
    pub text: String,
    pub rect: Rect,
}

impl Eye {
    pub fn watching(&self) -> bool {
        self.live.lock().unwrap().is_some()
    }

    /// Empieza a mirar, sin las ventanas de Benteveo ni las de las apps bloqueadas. Sin permiso no hace nada.
    pub fn start(&self, blocked: Blocked) -> anyhow::Result<()> {
        let mut live = self.live.lock().unwrap();
        if live.is_some() || !allowed() {
            return Ok(());
        }
        let content = shareable()?;
        // SAFETY: llamadas documentadas de ScreenCaptureKit, con objetos recién creados.
        unsafe {
            let main = CGMainDisplayID();
            let displays = content.displays();
            let d = displays.iter().find(|d| d.displayID() == main).or_else(|| displays.firstObject()).ok_or_else(|| anyhow::anyhow!("sin pantalla"))?;
            let own = std::process::id() as i32;
            let hide: Vec<Retained<SCRunningApplication>> = content.applications().iter().filter(|a| a.processID() == own || blocked.app(&a.bundleIdentifier().to_string())).collect();
            let out_of = hide.iter().map(|a| a.processID()).collect();
            let filter = SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(SCContentFilter::alloc(), &d, &NSArray::from_retained_slice(&hide), &NSArray::<SCWindow>::new());
            let scale = filter.pointPixelScale() as f64;
            let b = CGDisplayBounds(d.displayID());
            let cfg = SCStreamConfiguration::new();
            cfg.setWidth((b.size.width * scale) as usize);
            cfg.setHeight((b.size.height * scale) as usize);
            cfg.setMinimumFrameInterval(CMTime::new(1, 30));
            cfg.setShowsCursor(false);
            cfg.setPixelFormat(kCVPixelFormatType_32BGRA);
            cfg.setQueueDepth(4);
            let stream = SCStream::initWithFilter_configuration_delegate(SCStream::alloc(), &filter, &cfg, None);
            let out: Retained<Frames> = {
                let o = Frames::alloc().set_ivars(OutIvars { shared: self.shared.clone(), display: Rect { x: b.origin.x, y: b.origin.y, w: b.size.width, h: b.size.height }, scale });
                msg_send![super(o), init]
            };
            let q = DispatchQueue::new("app.benteveo.captura", None);
            stream.addStreamOutput_type_sampleHandlerQueue_error(ProtocolObject::from_ref(&*out), SCStreamOutputType::Screen, Some(&q)).map_err(|e| anyhow::anyhow!("{e}"))?;
            let (tx, rx) = mpsc::channel();
            let done = RcBlock::new(move |e: *mut NSError| {
                let _ = tx.send(e.as_ref().map(|e| e.localizedDescription().to_string()));
            });
            stream.startCaptureWithCompletionHandler(Some(&done));
            if let Some(e) = rx.recv_timeout(Duration::from_secs(3))? {
                anyhow::bail!(e);
            }
            *live = Some(Live { stream, _out: out, display: Rect { x: b.origin.x, y: b.origin.y, w: b.size.width, h: b.size.height }, scale, blocked, out: out_of });
        }
        Ok(())
    }

    /// Deja de mirar y suelta el último cuadro.
    pub fn stop(&self) {
        if let Some(l) = self.live.lock().unwrap().take() {
            unsafe { l.stream.stopCaptureWithCompletionHandler(None) };
        }
        *self.shared.seen.lock().unwrap() = Seen::default();
    }

    /// Cuándo cambió por última vez esa parte de la pantalla.
    pub fn last_change(&self, area: Rect) -> Option<Instant> {
        self.shared.seen.lock().unwrap().changes.iter().rev().find(|(_, r)| !r.intersect(&area).is_empty()).map(|c| c.0)
    }
    /// Píxeles por punto que usa el sistema al avisar qué cambió. Para diagnóstico.
    pub fn unit(&self) -> Option<f64> {
        self.shared.seen.lock().unwrap().unit
    }
    pub fn frames(&self) -> u64 {
        self.shared.seen.lock().unwrap().count
    }

    /// Duerme hasta que haya algo nuevo o pase `max`.
    pub fn wait(&self, max: Duration) {
        let s = self.shared.seen.lock().unwrap();
        let _ = self.shared.news.wait_timeout(s, max);
    }

    /// Recorte del último cuadro, en puntos de pantalla.
    fn crop(&self, area: Rect) -> Option<(CFRetained<CGImage>, Rect)> {
        let (display, scale) = {
            let l = self.live.lock().unwrap();
            let l = l.as_ref()?;
            // Una app bloqueada que se abrió después de empezar a mirar: mejor sin imagen que con ella adentro.
            if over(area).into_iter().any(|p| !l.out.contains(&p) && bundle_of(p).is_some_and(|b| l.blocked.app(&b))) {
                return None;
            }
            (l.display, l.scale)
        };
        let area = area.intersect(&display);
        if area.is_empty() {
            return None;
        }
        let s = self.shared.seen.lock().unwrap();
        let buf = &s.frame.as_ref()?.0;
        // SAFETY: se copia solo dentro del tamaño que declara el buffer, mientras está bloqueado.
        unsafe {
            CVPixelBufferLockBaseAddress(buf, CVPixelBufferLockFlags::ReadOnly);
            let (w, h, row, base) = (CVPixelBufferGetWidth(buf), CVPixelBufferGetHeight(buf), CVPixelBufferGetBytesPerRow(buf), CVPixelBufferGetBaseAddress(buf) as *const u8);
            let x0 = (((area.x - display.x) * scale) as usize).min(w);
            let y0 = (((area.y - display.y) * scale) as usize).min(h);
            let cw = ((area.w * scale) as usize).min(w - x0);
            let ch = ((area.h * scale) as usize).min(h - y0);
            let mut px = Vec::with_capacity(cw * ch * 4);
            if !base.is_null() {
                for y in y0..y0 + ch {
                    px.extend_from_slice(std::slice::from_raw_parts(base.add(y * row + x0 * 4), cw * 4));
                }
            }
            CVPixelBufferUnlockBaseAddress(buf, CVPixelBufferLockFlags::ReadOnly);
            drop(s);
            if px.is_empty() {
                return None;
            }
            let data = CFData::from_bytes(&px);
            let img = CGImage::new(
                cw,
                ch,
                8,
                32,
                cw * 4,
                CGColorSpace::new_device_rgb().as_deref(),
                CGBitmapInfo(CGImageAlphaInfo::NoneSkipFirst.0 | CGImageByteOrderInfo::Order32Little.0),
                CGDataProvider::with_cf_data(Some(&data)).as_deref(),
                std::ptr::null(),
                true,
                CGColorRenderingIntent::RenderingIntentDefault,
            )?;
            Some((img, area))
        }
    }

    /// JPEG del recorte. Conserva el detalle Retina hasta `max` píxeles de lado.
    pub fn jpeg(&self, area: Rect, max: i32) -> Option<Vec<u8>> {
        let (img, _) = self.crop(area)?;
        // SAFETY: claves y tipos documentados de ImageIO.
        unsafe {
            let out = CFMutableData::new(None, 0)?;
            let dst = CGImageDestination::with_data(&out, &CFString::from_static_str("public.jpeg"), 1, None)?;
            let (q, m) = (CFNumber::new_f64(0.8), CFNumber::new_i32(max));
            let opts = CFDictionary::<CFString, CFType>::from_slices(&[kCGImageDestinationLossyCompressionQuality, kCGImageDestinationImageMaxPixelSize], &[q.as_ref(), m.as_ref()]);
            dst.add_image(&img, Some(&*(&*opts as *const CFDictionary<CFString, CFType>).cast()));
            dst.finalize().then(|| out.to_vec())
        }
    }

    /// Lee el texto de la imagen en la compu, sin modelo.
    pub fn read_text(&self, area: Rect) -> Vec<Line> {
        let Some((img, area)) = self.crop(area) else { return vec![] };
        // SAFETY: Vision trabaja sobre la imagen recién creada.
        unsafe {
            let req = VNRecognizeTextRequest::new();
            req.setRecognitionLevel(VNRequestTextRecognitionLevel::Fast);
            req.setUsesLanguageCorrection(false);
            let h = VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), &img, &NSDictionary::new());
            let as_req: &VNRequest = &req;
            if h.performRequests_error(&NSArray::from_slice(&[as_req])).is_err() {
                return vec![];
            }
            let Some(found) = req.results() else { return vec![] };
            found
                .iter()
                .filter_map(|o| {
                    let text = o.topCandidates(1).firstObject()?.string().to_string();
                    // Vision mide desde abajo y en fracciones.
                    let b = o.boundingBox();
                    let rect = Rect { x: area.x + b.origin.x * area.w, y: area.y + (1.0 - b.origin.y - b.size.height) * area.h, w: b.size.width * area.w, h: b.size.height * area.h };
                    (text.trim().chars().count() > 1).then(|| Line { text: text.trim().to_string(), rect })
                })
                .collect()
        }
    }
}

struct Content(Retained<SCShareableContent>);
unsafe impl Send for Content {}

fn shareable() -> anyhow::Result<Retained<SCShareableContent>> {
    let (tx, rx) = mpsc::channel::<Result<Content, String>>();
    let done = RcBlock::new(move |c: *mut SCShareableContent, e: *mut NSError| {
        // SAFETY: el sistema pasa un objeto válido o nulo.
        let r = unsafe { Retained::retain(c) }.map(Content).ok_or_else(|| unsafe { e.as_ref() }.map_or("sin contenido".into(), |e| e.localizedDescription().to_string()));
        let _ = tx.send(r);
    });
    unsafe { SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false, false, &done) };
    rx.recv_timeout(Duration::from_secs(3))?.map(|c| c.0).map_err(|e| anyhow::anyhow!(e))
}
