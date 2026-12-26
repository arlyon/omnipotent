//! Fixed-workspace, single-frame OMNIBIN reader. The caller provides
//! storage and an exclusive arena, including the resident dictionary.
#![no_std]

use core::ptr::NonNull;
use omnipotent_format::{
    DocumentId, Record, RecordError,
    package::MAX_ARTICLE_BYTES,
    v3::{HEADER_BYTES, Layout},
};
use sha2::{Digest, Sha256};
use zstd_sys::{
    self as z, ZSTD_dictContentType_e::ZSTD_dct_fullDict, ZSTD_dictLoadMethod_e::ZSTD_dlm_byRef,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Io,
    Format(RecordError),
    Workspace,
    Dictionary,
    Frame,
    TooLarge,
    Decode,
}
impl From<RecordError> for Error {
    fn from(e: RecordError) -> Self {
        Self::Format(e)
    }
}

pub struct Decoder<'a> {
    layout: Layout,
    ctx: NonNull<z::ZSTD_DCtx>,
    dict: NonNull<z::ZSTD_DDict>,
    id: u32,
    // The other parts of this same exclusive borrow hold the static Zstd
    // objects and dictionary. None may move or be reused during 'a.
    scratch: &'a mut [u8],
}

impl<'a> Decoder<'a> {
    /// `read` must fill its complete destination at the absolute bundle offset.
    pub fn open(
        arena: &'a mut [u8],
        length: u64,
        mut read: impl FnMut(u64, &mut [u8]) -> Result<(), Error>,
    ) -> Result<Self, Error> {
        // The inner PQ8 directory occupies at most 2112 bytes. Reuse the
        // arena for mounting rather than putting a 6 KiB buffer on the stack.
        let prefix = arena
            .get_mut(..HEADER_BYTES + 2112)
            .ok_or(Error::Workspace)?;
        if length < prefix.len() as u64 {
            return Err(Error::Format(RecordError::Truncated));
        }
        read(0, prefix)?;
        let layout = Layout::parse(prefix, length)?;
        let len = layout.header().dictionary_bytes as usize;
        // SAFETY: pure size queries; the same pinned library and load mode
        // initialize both objects below. Both require eight-byte alignment.
        let (cs, ds) = unsafe {
            (
                z::ZSTD_estimateDCtxSize(),
                z::ZSTD_estimateDDictSize(len, ZSTD_dlm_byRef),
            )
        };
        let pad = arena.as_ptr().align_offset(8);
        let aligned = arena.get_mut(pad..).ok_or(Error::Workspace)?;
        let (ctx, rest) = aligned
            .split_at_mut_checked(cs.next_multiple_of(8))
            .ok_or(Error::Workspace)?;
        let (dd, rest) = rest
            .split_at_mut_checked(ds.next_multiple_of(8))
            .ok_or(Error::Workspace)?;
        let (bytes, scratch) = rest.split_at_mut_checked(len).ok_or(Error::Workspace)?;
        read(layout.dictionary().start, bytes)?;
        if Sha256::digest(&*bytes)[..] != layout.header().dictionary_sha256 {
            return Err(Error::Dictionary);
        }
        // SAFETY: ctx, dd, dictionary and scratch are disjoint slices of the
        // same arena, kept exclusively borrowed for the decoder's lifetime.
        // Static contexts have no free operation. The by-reference dictionary
        // is never modified after initialization.
        let (ctx, dict) = unsafe {
            (
                z::ZSTD_initStaticDCtx(ctx.as_mut_ptr().cast(), ctx.len()),
                z::ZSTD_initStaticDDict(
                    dd.as_mut_ptr().cast(),
                    dd.len(),
                    bytes.as_ptr().cast(),
                    len,
                    ZSTD_dlm_byRef,
                    ZSTD_dct_fullDict,
                ),
            )
        };
        let ctx = NonNull::new(ctx).ok_or(Error::Workspace)?;
        let dict = NonNull::new(dict.cast_mut()).ok_or(Error::Dictionary)?;
        // SAFETY: dict is a successfully initialized static DDict.
        let id = unsafe { z::ZSTD_getDictID_fromDDict(dict.as_ptr()) };
        if id == 0 {
            return Err(Error::Dictionary);
        }
        Ok(Self {
            layout,
            ctx,
            dict,
            id,
            scratch,
        })
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }
    pub fn articles(&self) -> u32 {
        self.layout.articles()
    }
    pub fn scratch_bytes(&self) -> usize {
        self.scratch.len()
    }

    /// Read one boundary pair and one frame. The returned record borrows the
    /// output area, so another read cannot overwrite an outstanding record.
    pub fn article(
        &mut self,
        id: DocumentId,
        mut read: impl FnMut(u64, &mut [u8]) -> Result<(), Error>,
    ) -> Result<&[u8], Error> {
        let mut pair = [0; 16];
        read(self.layout.pair_offset(id)?, &mut pair)?;
        let frame = self.layout.frame(id, &pair)?;
        let len = usize::try_from(frame.end - frame.start).map_err(|_| Error::TooLarge)?;
        let (input, output) = self
            .scratch
            .split_at_mut_checked(len)
            .ok_or(Error::TooLarge)?;
        read(frame.start, input)?;
        // Zstd frame descriptor bit 2: worker frames must contain checksums.
        if len < 5 || input[4] & 4 == 0 {
            return Err(Error::Frame);
        }
        let src = input.as_ptr().cast();
        // SAFETY: src remains readable for exactly len bytes. Reject trailing
        // frames and both unknown/error size sentinels before narrowing.
        let size = unsafe {
            if z::ZSTD_getDictID_fromFrame(src, len) != self.id
                || z::ZSTD_findFrameCompressedSize(src, len) != len
            {
                return Err(Error::Frame);
            }
            z::ZSTD_getFrameContentSize(src, len)
        };
        if size == 0 || size >= u64::MAX - 1 {
            return Err(Error::Frame);
        }
        if size > MAX_ARTICLE_BYTES as u64 || size > output.len() as u64 {
            return Err(Error::TooLarge);
        }
        let out = &mut output[..size as usize];
        // SAFETY: only &mut self can access the context. Input, output and
        // dictionary do not overlap. A Zstd error cannot equal this small size.
        let written = unsafe {
            z::ZSTD_decompress_usingDDict(
                self.ctx.as_ptr(),
                out.as_mut_ptr().cast(),
                out.len(),
                src,
                len,
                self.dict.as_ptr(),
            )
        };
        if written != out.len() {
            return Err(Error::Decode);
        }
        Record::parse(out)?;
        Ok(out)
    }
}
