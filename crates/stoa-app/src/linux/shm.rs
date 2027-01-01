use std::{os::fd::OwnedFd, ptr::NonNull, slice};

use rustix::{
    fs::{MemfdFlags, ftruncate, memfd_create},
    mm::{MapFlags, ProtFlags, mmap, munmap},
};
use wayrs_client::{
    Connection,
    protocol::{WlBuffer, WlShm, wl_buffer, wl_shm},
};

struct Buffer {
    width: u32,
    height: u32,
    length: usize,
    start: NonNull<u8>,
    buffer: WlBuffer,
    is_busy: bool,
}

impl Buffer {
    fn new<D: 'static>(
        conn: &mut Connection<D>,
        shm: WlShm,
        (width, height): (u32, u32),
        index: usize,
        on_release: fn(&mut D, usize),
    ) -> Result<Self, String> {
        let length = width as usize * 4 * height as usize;
        let file: OwnedFd =
            memfd_create(c"stoa", MemfdFlags::CLOEXEC).map_err(|e| format!("memfd: {e}"))?;
        ftruncate(&file, length as u64).map_err(|e| format!("ftruncate: {e}"))?;
        // SAFETY: a new mapping of a file that is `length` bytes long, unmapped only in `drop`.
        let start = unsafe {
            mmap(
                std::ptr::null_mut(),
                length,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                &file,
                0,
            )
        }
        .map_err(|e| format!("mmap: {e}"))?;
        let start = NonNull::new(start.cast()).ok_or("mmap returned nothing")?;
        let pool = shm.create_pool(conn, file, length as i32);
        let buffer = pool.create_buffer_with_cb(
            conn,
            0,
            width as i32,
            height as i32,
            width as i32 * 4,
            wl_shm::Format::Argb8888,
            move |ctx| {
                let wl_buffer::Event::Release = ctx.event;
                on_release(ctx.state, index);
            },
        );
        pool.destroy(conn);
        Ok(Self {
            width,
            height,
            length,
            start,
            buffer,
            is_busy: false,
        })
    }

    fn pixels(&mut self) -> &mut [u8] {
        // SAFETY: the mapping is `length` bytes long and `&mut self` keeps it unshared here.
        unsafe { slice::from_raw_parts_mut(self.start.as_ptr(), self.length) }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        // SAFETY: exactly the mapping made in `new`.
        let _ = unsafe { munmap(self.start.as_ptr().cast(), self.length) };
    }
}

#[derive(Default)]
pub struct Buffers([Option<Buffer>; 2]);

impl Buffers {
    pub fn release(&mut self, index: usize) {
        if let Some(buffer) = &mut self.0[index] {
            buffer.is_busy = false;
        }
    }

    pub fn is_ready(&self) -> bool {
        self.free().is_some()
    }

    fn free(&self) -> Option<usize> {
        let free = |b: &Option<Buffer>| b.as_ref().is_some_and(|b| !b.is_busy);
        self.0
            .iter()
            .position(free)
            .or_else(|| self.0.iter().position(Option::is_none))
    }

    pub fn next<D: 'static>(
        &mut self,
        conn: &mut Connection<D>,
        shm: WlShm,
        size: (u32, u32),
        on_release: fn(&mut D, usize),
    ) -> Result<(WlBuffer, &mut [u8]), String> {
        let index = self.free().ok_or("no free buffer")?;
        let slot = &mut self.0[index];
        if let Some(old) = slot.take_if(|b| (b.width, b.height) != size) {
            old.buffer.destroy(conn);
        }
        let buffer = match slot {
            Some(buffer) => buffer,
            None => slot.insert(Buffer::new(conn, shm, size, index, on_release)?),
        };
        buffer.is_busy = true;
        Ok((buffer.buffer, buffer.pixels()))
    }
}
