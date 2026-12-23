//! The file-order driver has no database or filesystem dependencies. Each
//! row pass borrows the same cluster-major sequence, not database key order.

#[derive(Clone, Copy)]
enum Column {
    Code,
    Vector,
    Passage,
}

#[derive(Clone, Copy)]
enum Field {
    ClusterEnd,
    CenterNorm,
    ArticleEnd,
    Article,
}

enum Part<'a, T> {
    Header,
    ClusterZero,
    Indexed(Field, usize),
    Padding,
    Centers,
    Books,
    Row(Column, &'a T),
    Norms,
    OffsetZero,
}

trait Emit<T, E> {
    fn emit(&mut self, part: Part<'_, T>) -> Result<(), E>;
}

#[inline]
fn group<T, E>(rows: &[T], column: Column, emit: &mut impl Emit<T, E>) -> Result<(), E> {
    let mut i = 0;
    while i < rows.len() {
        emit.emit(Part::Row(column, &rows[i]))?;
        i += 1;
    }
    Ok(())
}

#[inline]
fn rows<T, E>(groups: &[Vec<T>], column: Column, emit: &mut impl Emit<T, E>) -> Result<(), E> {
    let mut i = 0;
    while i < groups.len() {
        group(&groups[i], column, emit)?;
        i += 1;
    }
    Ok(())
}

#[inline]
fn indexed<T, E>(count: usize, field: Field, emit: &mut impl Emit<T, E>) -> Result<(), E> {
    let mut id = 0;
    while id < count {
        emit.emit(Part::Indexed(field, id))?;
        id += 1;
    }
    Ok(())
}

fn write<T, E>(groups: &[Vec<T>], docs: u32, emit: &mut impl Emit<T, E>) -> Result<(), E> {
    emit.emit(Part::Header)?;
    emit.emit(Part::ClusterZero)?;
    indexed(groups.len(), Field::ClusterEnd, emit)?;
    indexed(groups.len(), Field::CenterNorm, emit)?;
    emit.emit(Part::Padding)?;
    emit.emit(Part::Centers)?;
    emit.emit(Part::Books)?;
    rows(groups, Column::Code, emit)?;
    rows(groups, Column::Vector, emit)?;
    emit.emit(Part::Norms)?;
    rows(groups, Column::Passage, emit)?;
    emit.emit(Part::OffsetZero)?;
    indexed(docs as usize, Field::ArticleEnd, emit)?;
    indexed(docs as usize, Field::Article, emit)
}

// The adapter supplies individual records and writes bytes. The driver
// owns the cumulative offsets and decides when to buffer and flush norms.
pub trait Output<T, E> {
    fn bytes(&mut self, bytes: &[u8]) -> Result<(), E>;
    fn header(&mut self) -> Result<(), E>;
    fn cluster_len(&self, i: usize) -> Result<u32, E>;
    fn center_norm(&self, i: usize) -> u32;
    fn padding(&mut self) -> Result<(), E>;
    fn centers(&mut self) -> Result<(), E>;
    fn books(&mut self) -> Result<(), E>;
    fn code(&mut self, row: &T) -> Result<(), E>;
    fn vector(&mut self, row: &T) -> Result<u32, E>;
    fn norms(&mut self, norms: &[[u8; 4]]) -> Result<(), E>;
    fn passage(&mut self, row: &T) -> Result<(), E>;
    fn article_len(&self, i: usize) -> Result<u64, E>;
    fn article(&mut self, i: usize) -> Result<(), E>;
    fn overflow(&self, article: bool) -> E;
}

struct Writer<O> {
    out: O,
    offset: u32,
    arena: u64,
    norms: Vec<[u8; 4]>,
}

impl<T, E, O: Output<T, E>> Emit<T, E> for Writer<O> {
    fn emit(&mut self, part: Part<'_, T>) -> Result<(), E> {
        match part {
            Part::Header => self.out.header(),
            Part::ClusterZero => self.out.bytes(&0u32.to_le_bytes()),
            Part::Indexed(Field::ClusterEnd, i) => {
                let n = self.out.cluster_len(i)?;
                let Some(stop) = self.offset.checked_add(n) else {
                    return Err(self.out.overflow(false));
                };
                self.offset = stop;
                self.out.bytes(&stop.to_le_bytes())
            }
            Part::Indexed(Field::CenterNorm, i) => {
                let norm = self.out.center_norm(i);
                self.out.bytes(&norm.to_le_bytes())
            }
            Part::Padding => self.out.padding(),
            Part::Centers => self.out.centers(),
            Part::Books => self.out.books(),
            Part::Row(Column::Code, row) => self.out.code(row),
            Part::Row(Column::Vector, row) => {
                // The last cluster endpoint bounds the entire norm column.
                if self.norms.len() >= self.offset as usize {
                    return Err(self.out.overflow(false));
                }
                let norm = self.out.vector(row)?;
                self.norms.push(norm.to_le_bytes());
                Ok(())
            }
            Part::Norms => self.out.norms(&self.norms),
            Part::Row(Column::Passage, row) => self.out.passage(row),
            Part::OffsetZero => self.out.bytes(&0u64.to_le_bytes()),
            Part::Indexed(Field::ArticleEnd, i) => {
                let n = self.out.article_len(i)?;
                let Some(stop) = self.arena.checked_add(n) else {
                    return Err(self.out.overflow(true));
                };
                self.arena = stop;
                self.out.bytes(&stop.to_le_bytes())
            }
            Part::Indexed(Field::Article, i) => self.out.article(i),
        }
    }
}

pub fn serialize<T, E, O: Output<T, E>>(
    groups: &[Vec<T>],
    docs: u32,
    out: O,
    capacity: usize,
) -> Result<O, E> {
    let mut writer = Writer {
        out,
        offset: 0,
        arena: 0,
        norms: Vec::with_capacity(capacity),
    };
    write(groups, docs, &mut writer)?;
    Ok(writer.out)
}
