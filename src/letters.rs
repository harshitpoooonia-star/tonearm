//! Windows: the words and symbols on the glass, as coverage from DirectWrite. The fonts come with the program.
use std::ffi::c_void;
use std::sync::{Arc, Mutex};
use tonearm::face::{Letters, Words};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::*;

pub const REGULAR: &[u8] = include_bytes!("../assets/type/inter-regular.ttf");
const FILES: [&[u8]; 3] = [REGULAR, include_bytes!("../assets/type/inter-semibold.ttf"), include_bytes!("../assets/type/symbols.ttf")];

pub struct Write {
    make: IDWriteFactory5,
    fonts: IDWriteFontCollection1,
}

impl Write {
    pub fn new() -> Result<Write> {
        unsafe {
            let make: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let loader = make.CreateInMemoryFontFileLoader()?;
            make.RegisterFontFileLoader(&loader)?;
            let set = make.CreateFontSetBuilder()?;
            for f in FILES {
                set.AddFontFile(&loader.CreateInMemoryFontFileReference(&make, f.as_ptr() as _, f.len() as u32, None::<&IUnknown>)?)?;
            }
            let fonts = make.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)?;
            Ok(Write { make, fonts })
        }
    }

    unsafe fn try_draw(&self, words: &Words, w: usize, h: usize) -> Result<Vec<u8>> {
        unsafe {
            // the semibold file is a weight of the same family here, whatever it calls itself
            let family = if words.symbol { w!("Tonearm Symbols") } else { w!("Inter") };
            let weight = if words.bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
            let format = self.make.CreateTextFormat(family, &self.fonts, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, words.size, w!(""))?;
            // how far the letters reach above and below their line, in both fonts
            let (up, down) = if words.symbol { (0.9375, 0.0625) } else { (0.96875, 0.2412) };
            let base = (words.line - (up + down) * words.size) / 2.0 + up * words.size;
            format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, words.line, base.round())?;
            format.SetTextAlignment(if words.side == 0.5 { DWRITE_TEXT_ALIGNMENT_CENTER } else if words.side == 1.0 { DWRITE_TEXT_ALIGNMENT_TRAILING } else { DWRITE_TEXT_ALIGNMENT_LEADING })?;
            if !words.wrap {
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                if !words.symbol {
                    let dots = self.make.CreateEllipsisTrimmingSign(&format)?;
                    format.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
                }
            }
            let text: Vec<u16> = words.text.encode_utf16().collect();
            let layout = self.make.CreateTextLayout(&text, &format, w as f32, h as f32)?;
            if words.time {
                let digits = self.make.CreateTypography()?;
                digits.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
                layout.SetTypography(&digits, DWRITE_TEXT_RANGE { startPosition: 0, length: text.len() as u32 })?;
            }
            let ink = Arc::new(Mutex::new(vec![0u8; w * h]));
            let pen: IDWriteTextRenderer = Pen { make: self.make.clone(), ink: ink.clone(), w, h }.into();
            layout.Draw(None, &pen, 0.0, 0.0)?;
            Ok(std::mem::take(&mut *ink.lock().unwrap()))
        }
    }
}

impl Letters for Write {
    fn draw(&self, words: &Words, w: usize, h: usize) -> Vec<u8> {
        unsafe { self.try_draw(words, w, h) }.unwrap_or_else(|_| vec![0; w * h])
    }
}

/// Gets the letters of a layout one run at a time.
#[implement(IDWriteTextRenderer)]
struct Pen {
    make: IDWriteFactory5,
    ink: Arc<Mutex<Vec<u8>>>,
    w: usize,
    h: usize,
}

impl IDWritePixelSnapping_Impl for Pen_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const c_void) -> Result<BOOL> {
        Ok(false.into())
    }
    fn GetCurrentTransform(&self, _: *const c_void, t: *mut DWRITE_MATRIX) -> Result<()> {
        unsafe { *t = DWRITE_MATRIX { m11: 1.0, m22: 1.0, ..Default::default() } };
        Ok(())
    }
    fn GetPixelsPerDip(&self, _: *const c_void) -> Result<f32> {
        Ok(1.0)
    }
}

impl IDWriteTextRenderer_Impl for Pen_Impl {
    fn DrawGlyphRun(&self, _: *const c_void, x: f32, y: f32, how: DWRITE_MEASURING_MODE, run: *const DWRITE_GLYPH_RUN, _: *const DWRITE_GLYPH_RUN_DESCRIPTION, _: Ref<IUnknown>) -> Result<()> {
        unsafe {
            let make: IDWriteFactory2 = self.make.cast()?;
            let a = make.CreateGlyphRunAnalysis(run, None, DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, how, DWRITE_GRID_FIT_MODE_DISABLED, DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE, x, y)?;
            // with grey edges this is one byte for each pixel, whatever its name says
            let r: RECT = a.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1)?;
            let (rw, rh) = ((r.right - r.left).max(0) as usize, (r.bottom - r.top).max(0) as usize);
            if rw * rh == 0 {
                return Ok(());
            }
            let mut px = vec![0; rw * rh];
            a.CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &r, &mut px)?;
            let mut ink = self.ink.lock().unwrap();
            for (i, v) in px.into_iter().enumerate() {
                let (x, y) = (r.left + (i % rw) as i32, r.top + (i / rw) as i32);
                if (0..self.w as i32).contains(&x) && (0..self.h as i32).contains(&y) {
                    let to = &mut ink[y as usize * self.w + x as usize];
                    *to = (*to).max(v);
                }
            }
            Ok(())
        }
    }
    fn DrawUnderline(&self, _: *const c_void, _: f32, _: f32, _: *const DWRITE_UNDERLINE, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }
    fn DrawStrikethrough(&self, _: *const c_void, _: f32, _: f32, _: *const DWRITE_STRIKETHROUGH, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }
    fn DrawInlineObject(&self, _: *const c_void, x: f32, y: f32, dots: Ref<IDWriteInlineObject>, side: BOOL, back: BOOL, _: Ref<IUnknown>) -> Result<()> {
        // the dots after words that were cut off
        let me: IDWriteTextRenderer = self.to_interface();
        unsafe { dots.ok()?.Draw(None, &me, x, y, side.as_bool(), back.as_bool(), None::<&IUnknown>) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_symbols_come_out() {
        let write = Write::new().unwrap();
        // a family it doesn't know would come from the system, without a word
        let (mut at, mut known) = (0, Default::default());
        unsafe { write.fonts.FindFamilyName(w!("Inter"), &mut at, &mut known) }.unwrap();
        assert!(known.as_bool());
        let bold = unsafe { write.fonts.GetFontFamily(at).unwrap().GetFirstMatchingFont(DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).unwrap().GetWeight() };
        assert_eq!(bold, DWRITE_FONT_WEIGHT_SEMI_BOLD);
        let count = |text: &str, bold: bool, symbol: bool| {
            let words = Words { text, size: 20.0, line: 28.0, bold, time: false, symbol, side: 0.0, wrap: false };
            write.draw(&words, 120, 28).iter().map(|v| *v as usize).sum::<usize>() / 255
        };
        let (thin, thick) = (count("Tonearm", false, false), count("Tonearm", true, false));
        assert!(thin > 200 && thick > thin * 11 / 10, "{thin} {thick}");
        assert!(count("\u{E000}", false, true) > 60);
        assert!(count("日本", false, false) > 60, "other scripts come from the system");
        // a long name ends in dots, and nothing is drawn past the box
        let long = count("Tonearm Tonearm Tonearm Tonearm", false, false);
        assert!(long > thin && long < thin * 3, "{long}");
    }
}
