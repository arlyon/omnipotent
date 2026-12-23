import Catalog
import Wire

open Aeneas Aeneas.Std Result omnipotent_format
namespace Omnipotent.V2
open Catalog Wire

abbrev Stream := List U8

-- Only fixed-size casts are external. Counts, section order, offsets, padding,
-- regrouping and the end-of-file check are decisions of the format itself.
structure Views where
  header : View bundle.Header
  word : View U32
  wide : View U64
  vector : View Query
  book : View Books
  code : View Code
  passage : View Passage
  headerLayout : header.encode = headerBytes
  wordLayout : ∀ x, word.encode x = (core.num.U32.to_le_bytes x).val
  wideLayout : ∀ x, wide.encode x = (core.num.U64.to_le_bytes x).val
  vectorLayout : ∀ x, vector.encode x = x.val.map (fun i => ⟨i.bv⟩)
  bookLayout : ∀ x, book.encode x = x.val.flatMap fun table =>
    table.val.flatMap fun row => row.val.map (fun i => ⟨i.bv⟩)
  codeLayout : ∀ x, code.encode x = x.val
  passageLayout : ∀ p, passage.encode p = [p.article, p.node, p.start, p.stop].flatMap word.encode

variable {α : Type}

def readMany (v : View α) : Nat → Stream → Option (List α × Stream)
  | 0, bs => some ([], bs)
  | n+1, bs => do
    let (x, rest) ← v.readPrefix bs
    let (xs, tail) ← readMany v n rest
    return (x :: xs, tail)

theorem many_spec (v : View α) (n : Nat) (bs : Stream) (xs : List α) (tail : Stream) :
    readMany v n bs = some (xs, tail) ↔ xs.length = n ∧ bs = xs.flatMap v.encode ++ tail := by
  induction n generalizing bs xs with
  | zero => cases xs <;> simp [readMany, eq_comm]
  | succ n ih =>
    cases xs with
    | nil => simp [readMany, Option.bind_eq_some_iff]
    | cons x xs =>
      simp [readMany, Option.bind_eq_some_iff, Prod.exists, read_prefix, ih, List.append_assoc]
      grind

private theorem read_written (v : View α) (xs : List α) (tail : Stream) :
    readMany v xs.length (xs.flatMap v.encode ++ tail) = some (xs, tail) :=
  (many_spec ..).mpr ⟨rfl, rfl⟩

-- Compute absolute end offsets in the same order as the streaming writer.
def ends (base : Nat) : List Nat → List Nat
  | [] => []
  | n::ns => (base+n) :: ends (base+n) ns

-- The reader sees absolute boundaries, not the original counts.
def lengths (empty : Bool) (base : Nat) : List Nat → Option (List Nat)
  | [] => some []
  | x::xs => do
    guard (base < x ∨ (empty = true ∧ base = x))
    return (x-base) :: (← lengths empty x xs)

theorem lengths_spec (empty : Bool) (base : Nat) (xs ns : List Nat) :
    lengths empty base xs = some ns ↔ xs = ends base ns ∧ (∀ n ∈ ns, empty = true ∨ 0 < n) := by
  induction xs generalizing base ns with
  | nil => cases ns <;> simp [lengths, ends]
  | cons x xs ih =>
    cases ns with
    | nil => simp [lengths, ends, Option.bind_eq_some_iff]
    | cons n ns =>
      simp [lengths, ends, Option.bind_eq_some_iff, ih, guard]
      grind

theorem ends_size (base : Nat) (ns : List Nat) : (ends base ns).length = ns.length := by
  induction ns generalizing base <;> simp [ends, *]

-- This is the inverse of flattening rows within clusters or concatenating
-- opaque articles. Empty groups are meaningful for clusters only.
def groups : List Nat → List α → List (List α)
  | [], _ => []
  | n::ns, xs => xs.take n :: groups ns (xs.drop n)

theorem regroup (xs : List (List α)) : groups (xs.map List.length) xs.flatten = xs := by
  induction xs <;> simp [groups, *]

def splitRows (codes : List Code) (vectors : List Query) (norms : List U32) (refs : List Passage) :=
  List.zipWith (fun (c,v) (n,p) => Row.mk c v n p) (codes.zip vectors) (norms.zip refs)

theorem row_identity (rows : List Row) :
    splitRows (rows.map Row.code) (rows.map Row.vector) (rows.map Row.norm) (rows.map Row.passage) = rows := by
  induction rows with
  | nil => rfl
  | cons x xs ih => exact congrArg (x :: ·) ih

def rebuild (centers : List Query) (norms : List U32) (rows : List (List Row)) :=
  List.zipWith (fun (v,n) rs => Cluster.mk v n rs) (centers.zip norms) rows

private theorem rebuild_id (cs : List Cluster) :
    rebuild (cs.map Cluster.center) (cs.map Cluster.norm) (cs.map Cluster.rows) = cs := by
  induction cs with
  | nil => rfl
  | cons c cs ih => exact congrArg (c :: ·) ih

def narrow (ty : UScalarTy) (n : Nat) : UScalar ty := ⟨BitVec.ofNat _ n⟩

def header (b : Bundle) : bundle.Header :=
  ⟨bundle.MAGIC, core.num.U32.to_le_bytes (narrow .U32 b.clusters.length),
   core.num.U32.to_le_bytes (narrow .U32 b.articles.length),
   Aeneas.Std.Array.make 8#usize (List.ofFn b.tag) (by simp),
   Aeneas.Std.Array.make 4#usize [80#u8, 81#u8, 56#u8, 73#u8],
   narrow .U8 b.centerBits.val, narrow .U8 b.bookBits.val, 8#u8, 0#u8⟩

def sizes (cs : List Cluster) := (cs.map Cluster.rows).map List.length

def Valid (b : Bundle) : Prop :=
  b.clusters.length ≤ 256 ∧ b.articles.length < 2^32 ∧ (sizes b.clusters).sum < 2^32 ∧
  b.articles.flatten.length < 2^64 ∧ ∀ a ∈ b.articles, 0 < a.length

theorem narrow_val (ty : UScalarTy) (n : Nat) (h : n < 2^ty.numBits) :
    (narrow ty n).val = n := Nat.mod_eq_of_lt h

theorem header_fields (b : Bundle) (hv : Valid b) :
    Layout.Valid (header b) ∧ Layout.clusters (header b) = b.clusters.length ∧
    Layout.articles (header b) = b.articles.length ∧ (header b).center_bits.val = b.centerBits.val ∧
    (header b).book_bits.val = b.bookBits.val := by
  have hc : b.clusters.length < 2^UScalarTy.U32.numBits := by have := hv.1; norm_num; omega
  have hx : b.centerBits.val < 2^UScalarTy.U8.numBits := by norm_num; omega
  have hy : b.bookBits.val < 2^UScalarTy.U8.numBits := by norm_num; omega
  have h := Layout.from_tag_spec (narrow .U32 b.clusters.length) (narrow .U32 b.articles.length)
    (header b).model (header b).center_bits (header b).book_bits
  rw [show bundle.Header.from_tag (narrow .U32 b.clusters.length) (narrow .U32 b.articles.length)
    (header b).model (header b).center_bits (header b).book_bits = ok (header b) by
      simp [bundle.Header.from_tag, header, lift], WP.spec_ok] at h
  have x : (header b).center_bits.val = b.centerBits.val := narrow_val _ _ hx
  have y : (header b).book_bits.val = b.bookBits.val := narrow_val _ _ hy
  rw [narrow_val _ _ hc, narrow_val .U32 _ hv.2.1, x, y] at h
  exact ⟨h.2.2.2.2.2.mpr ⟨hv.1, by omega, by omega⟩, h.2.1, h.2.2.1, x, y⟩

theorem offsets_id (ty : UScalarTy) (base : Nat) (ns : List Nat)
    (fit : base + ns.sum < 2^ty.numBits) :
    ((ends base ns).map (narrow ty)).map UScalar.val = ends base ns := by
  induction ns generalizing base with
  | nil => rfl
  | cons n ns ih =>
    rw [List.sum_cons] at fit
    simp only [ends, List.map_cons, narrow_val ty (base+n) (by omega), ih (base+n) (by omega)]

def padding (n : Nat) := List.replicate (12 - 8 * (n % 2)) 0#u8

def directory (v : Views) (b : Bundle) : Stream :=
  headerBytes (header b) ++
  ((0#u32 :: (ends 0 (sizes b.clusters)).map (narrow .U32)).flatMap v.word.encode ++
  ((b.clusters.map Cluster.norm).flatMap v.word.encode ++ padding b.clusters.length))

def encode (v : Views) (b : Bundle) : Stream :=
  let rows := (b.clusters.map Cluster.rows).flatten
  directory v b ++ ((b.clusters.map Cluster.center).flatMap v.vector.encode ++
  (v.book.encode b.books ++ ((rows.map Row.code).flatMap v.code.encode ++
  ((rows.map Row.vector).flatMap v.vector.encode ++ ((rows.map Row.norm).flatMap v.word.encode ++
  ((rows.map Row.passage).flatMap v.passage.encode ++
  ((0#u64 :: (ends 0 (b.articles.map List.length)).map (narrow .U64)).flatMap v.wide.encode ++
  b.articles.flatten)))))))

structure Directory where
  h : bundle.Header
  counts : List Nat
  norms : List U32

private instance (h : bundle.Header) : Decidable (Layout.Valid h) := by
  unfold Layout.Valid Layout.Version; infer_instance

def parseDirectory (v : Views) (bs : Stream) : Option (Directory × Stream) := do
  let (h, rest) ← v.header.readPrefix bs
  guard (Layout.Valid h)
  let n := Layout.clusters h
  let (table, rest) ← readMany v.word (n+1) rest
  guard (table.head? = some 0#u32)
  let counts ← lengths true 0 (table.tail.map UScalar.val)
  let (norms, rest) ← readMany v.word n rest
  guard (rest.take (padding n).length = padding n)
  return (⟨h, counts, norms⟩, rest.drop (padding n).length)

theorem directory_roundtrip (v : Views) (b : Bundle) (hv : Valid b) (tail : Stream) :
    parseDirectory v (directory v b ++ tail) =
      some (⟨header b, sizes b.clusters, b.clusters.map Cluster.norm⟩, tail) := by
  obtain ⟨valid, hc, _⟩ := header_fields b hv
  let table := 0#u32 :: (ends 0 (sizes b.clusters)).map (narrow .U32)
  have ht : table.length = b.clusters.length + 1 := by simp [table, ends_size, sizes]
  have hn : (b.clusters.map Cluster.norm).length = b.clusters.length := List.length_map _
  have hl : lengths true 0 (table.tail.map UScalar.val) = some (sizes b.clusters) := by
    rw [lengths_spec]
    exact ⟨offsets_id .U32 0 _ (by rw [Nat.zero_add]; exact hv.2.2.1), by simp⟩
  have hr (bs : Stream) : v.header.readPrefix (headerBytes (header b) ++ bs) = some (header b, bs) :=
    (read_prefix ..).mpr (by rw [v.headerLayout])
  have ht' := read_written v.word table
  rw [ht] at ht'
  have hn' := read_written v.word (b.clusters.map Cluster.norm)
  rw [hn] at hn'
  have head : table.head? = some 0#u32 := rfl
  unfold table at ht' head hl
  simp only [parseDirectory, directory, List.append_assoc, hr, Bind.bind, Option.bind_some, guard, valid,
    ↓reduceIte, pure, hc, ht', hn', hl, List.take_left, List.drop_left, head]

def decode (v : Views) (bs : Stream) : Option Bundle := do
  let (d, rest) ← parseDirectory v bs
  let rows := d.counts.sum
  let (centers, rest) ← readMany v.vector (Layout.clusters d.h) rest
  let (books, rest) ← v.book.readPrefix rest
  let (codes, rest) ← readMany v.code rows rest
  let (vectors, rest) ← readMany v.vector rows rest
  let (norms, rest) ← readMany v.word rows rest
  let (refs, rest) ← readMany v.passage rows rest
  let (table, arena) ← readMany v.wide (Layout.articles d.h + 1) rest
  guard (table.head? = some 0#u64)
  let ns ← lengths false 0 (table.tail.map UScalar.val)
  guard (ns.sum = arena.length)
  let cs := rebuild centers d.norms (groups d.counts (splitRows codes vectors norms refs))
  let tag : Fin 8 → U8 := fun i => d.h.model.val[i.val]!
  if hc : d.h.center_bits.val < 15 then
    if hb : d.h.book_bits.val < 15 then
      return ⟨tag, ⟨_, hc⟩, ⟨_, hb⟩, books, cs, groups ns arena⟩
  none

private theorem read_map {β : Type} (v : View α) (f : β → α) (xs : List β) (tail : Stream) :
    readMany v xs.length ((xs.map f).flatMap v.encode ++ tail) = some (xs.map f, tail) := by
  simpa only [List.length_map] using read_written v (xs.map f) tail

theorem roundtrip (v : Views) (b : Bundle) (hv : Valid b) : decode v (encode v b) = some b := by
  obtain ⟨_, hc, ha, hx, hy⟩ := header_fields b hv
  have rows : (sizes b.clusters).sum = (b.clusters.map Cluster.rows).flatten.length :=
    (List.length_flatten ..).symm
  let ns := b.articles.map List.length
  let table := 0#u64 :: (ends 0 ns).map (narrow .U64)
  have hn : ns.sum = b.articles.flatten.length := (List.length_flatten ..).symm
  have ht : table.length = b.articles.length + 1 := by simp [table, ends_size, ns]
  have head : table.head? = some 0#u64 := rfl
  have hl : lengths false 0 (table.tail.map UScalar.val) = some ns := by
    rw [lengths_spec]
    refine ⟨offsets_id .U64 0 ns (by rw [Nat.zero_add, hn]; exact hv.2.2.2.1), ?_⟩
    simpa [ns] using hv.2.2.2.2
  have ht' := read_written v.wide table
  rw [ht] at ht'
  have book (tail : Stream) : v.book.readPrefix (v.book.encode b.books ++ tail) = some (b.books, tail) :=
    (read_prefix ..).mpr rfl
  have tag : (fun i : Fin 8 => (header b).model.val[i.val]!) = b.tag := by
    funext i
    simp only [header, Std.Array.make_val, getElem!_pos (List.ofFn b.tag) i.val (by simp), List.getElem_ofFn]
  have groups_id : groups (sizes b.clusters) (b.clusters.map Cluster.rows).flatten =
      b.clusters.map Cluster.rows := regroup _
  have articles_id : groups ns b.articles.flatten = b.articles := regroup _
  unfold table at ht' head hl
  unfold ns at ht' head hl hn articles_id
  simp only [decode, encode, directory_roundtrip v b hv, Bind.bind, Option.bind_some, hc, ha, rows,
    read_map, book, ht', guard, head, ↓reduceIte, pure, hl, hn, row_identity, groups_id,
    rebuild_id, articles_id, tag]
  split <;> [split; skip] <;> first | omega | congr 3

-- Soundness starts with arbitrary bytes, not just files produced by encode.
private theorem ends_bound (limit base : Nat) (ns : List Nat) (start : base < limit)
    (bound : ∀ n ∈ ends base ns, n < limit) : base + ns.sum < limit := by
  induction ns generalizing base with
  | nil => simpa using start
  | cons n ns ih =>
    simp only [ends, List.forall_mem_cons] at bound
    simpa [Nat.add_assoc] using ih (base+n) bound.1 bound.2

private theorem table_sound {ty : UScalarTy} (empty : Bool) (n : Nat) (table : List (UScalar ty))
    (ns : List Nat) (size : table.length = n+1)
    (parsed : lengths empty 0 (table.tail.map UScalar.val) = some ns) :
    ns.length = n ∧ ns.sum < 2^ty.numBits ∧ (∀ x ∈ ns, empty = true ∨ 0 < x) := by
  obtain ⟨eq, valid⟩ := (lengths_spec ..).mp parsed
  have len := congrArg List.length eq
  simp [ends_size, size] at len
  refine ⟨len.symm, ?_, valid⟩
  rw [← Nat.zero_add ns.sum]
  apply ends_bound _ _ _ (by positivity)
  rw [← eq]
  exact List.forall_mem_map.mpr fun x _ => x.bv.isLt

theorem directory_sound (v : Views) (bs tail : Stream) (d : Directory)
    (parsed : parseDirectory v bs = some (d, tail)) :
    Layout.Valid d.h ∧ d.counts.length = Layout.clusters d.h ∧
    d.norms.length = Layout.clusters d.h ∧ d.counts.sum < 2^32 ∧
    bs.length = Layout.dirSize d.h + tail.length := by
  simp only [parseDirectory, Bind.bind, Option.bind_eq_some_iff, Prod.exists, read_prefix, many_spec,
    guard, pure, Option.some.injEq, Prod.mk.injEq] at parsed
  obtain ⟨h, rest, hbs, _, valid, table, more, ⟨ht, hr⟩, _, _, ns, hn, norms, last,
    ⟨hl, he⟩, _, pad, rfl, rfl⟩ := parsed
  obtain ⟨hs, fit, _⟩ := table_sound true _ _ _ ht hn
  have valid' : Layout.Valid h := by simpa using valid
  refine ⟨valid', hs, hl, fit, ?_⟩
  have hw : v.word.width = 4 := by
    have w := v.word.size 0#u32
    rw [v.wordLayout] at w
    exact w.symm.trans (by simp)
  have len := congrArg List.length (show last.take (padding (Layout.clusters h)).length =
      padding (Layout.clusters h) by simpa using pad)
  simp only [List.length_take] at len
  simp only [hbs, hr, he, v.headerLayout, header_size, List.length_append, List.length_drop,
    List.length_flatMap, v.word.size, List.map_const', List.sum_replicate, smul_eq_mul, ht, hl, hw]
  simp [padding, Layout.dirSize] at len ⊢
  omega

theorem partition (ns : List Nat) (xs : List α) (len : ns.sum = xs.length) :
    (groups ns xs).map List.length = ns ∧ (groups ns xs).flatten = xs := by
  induction ns generalizing xs with
  | nil => simp at len; simp [groups, len]
  | cons n ns ih =>
    rw [List.sum_cons] at len
    obtain ⟨h, e⟩ := ih (xs.drop n) (by rw [List.length_drop]; omega)
    simp [groups, h, e, show n ≤ xs.length by omega]

theorem rebuilt (centers : List Query) (norms : List U32) (rows : List (List Row))
    (hc : centers.length = rows.length) (hn : norms.length = rows.length) :
    let cs := rebuild centers norms rows
    cs.map Cluster.center = centers ∧ cs.map Cluster.norm = norms ∧ cs.map Cluster.rows = rows := by
  induction rows generalizing centers norms with
  | nil => simp at hc hn; simp [hc,hn,rebuild]
  | cons r rs ih =>
    cases centers <;> cases norms <;> simp at hc hn
    simpa [rebuild] using ih _ _ hc hn

theorem decode_sound (v : Views) (bs : Stream) (b : Bundle) (parsed : decode v bs = some b) :
    Valid b := by
  simp only [decode, Bind.bind, Option.bind_eq_some_iff, Prod.exists, many_spec, guard, pure] at parsed
  obtain ⟨d, rest, hd, centers, _, ⟨hc, _⟩, books, _, _, codes, _, ⟨h1, _⟩,
    vectors, _, ⟨h2, _⟩, norms, _, ⟨h3, _⟩, refs, _, ⟨h4, _⟩, table, arena, ⟨ht, _⟩,
    _, _, ns, hl, _, hlen, result⟩ := parsed
  obtain ⟨valid, counts, normsLen, fits, _⟩ := directory_sound v bs rest d hd
  obtain ⟨num, size, positive⟩ := table_sound false _ _ _ ht hl
  have len : ns.sum = arena.length := by simpa using hlen
  obtain ⟨sizesA, flat⟩ := partition ns arena len
  let rows := splitRows codes vectors norms refs
  have rowsLen : d.counts.sum = rows.length := by simp [rows, splitRows, h1, h2, h3, h4]
  have sizesC := (partition _ _ rowsLen).1
  have n := congrArg List.length sizesC
  rw [List.length_map, counts] at n
  have eq := (rebuilt centers d.norms _ (hc.trans n.symm) (normsLen.trans n.symm)).2.2
  have m := congrArg List.length sizesA
  rw [List.length_map, num] at m
  have c := congrArg List.length eq
  rw [List.length_map, n] at c
  split at result <;> [split at result; skip] <;> try contradiction
  cases Option.some.inj result
  unfold Valid sizes
  unfold rows at c eq sizesC
  simp only [c, m, eq, sizesC, flat]
  refine ⟨valid.2.1, (core.num.U32.from_le_bytes d.h.articles).bv.isLt, fits, len ▸ size, ?_⟩
  intro a ha
  have pos : a.length ∈ ns := sizesA ▸ List.mem_map_of_mem ha
  simpa using positive a.length pos

-- The extracted Rust body splitter, not just the model decoder, must recover
-- the exact bytes of each writer column. No premise about where columns end.
theorem column_size (v : View α) (xs : List α) :
    (xs.flatMap v.encode).length = v.width * xs.length := by
  simp [v.size, Nat.mul_comm]

theorem width_of (v : View α) (n : Nat) (h : ∀ x, (v.encode x).length = n) : v.width = n := by
  obtain ⟨x, _⟩ := v.total (List.replicate v.width 0#u8) (by simp)
  exact (v.size x).symm.trans (h x)

theorem rust_payload (v : Views) (b : Bundle) (input : Slice U8) (c r a : Usize)
    (hc : c.val = b.clusters.length) (hr : r.val = (b.clusters.map Cluster.rows).flatten.length)
    (ha : a.val = b.articles.length + 1) (bytes : directory v b ++ input.val = encode v b) :
    bundle.payload input c r a ⦃ res => match res with
    | .Err _ => False
    | .Ok p =>
      let rows := (b.clusters.map Cluster.rows).flatten
      p.centroids.val = (b.clusters.map Cluster.center).flatMap v.vector.encode ∧
      p.books.val = v.book.encode b.books ∧ p.codes.val = (rows.map Row.code).flatMap v.code.encode ∧
      p.vectors.val = (rows.map Row.vector).flatMap v.vector.encode ∧
      p.norms.val = (rows.map Row.norm).flatMap v.word.encode ∧
      p.passages.val = (rows.map Row.passage).flatMap v.passage.encode ∧
      p.offsets.val = (0#u64 :: (ends 0 (b.articles.map List.length)).map (narrow .U64)).flatMap v.wide.encode ∧
      p.articles.val = b.articles.flatten ⦄ := by
  have word := width_of v.word 4 (by intro x; rw [v.wordLayout]; simp)
  have wide := width_of v.wide 8 (by intro x; rw [v.wideLayout]; simp)
  have code := width_of v.code 32 (by intro x; rw [v.codeLayout]; simp)
  have vec := width_of v.vector 256 (by intro x; rw [v.vectorLayout]; simp)
  have ref := width_of v.passage 16 (by intro x; rw [v.passageLayout, column_size, word]; rfl)
  have book : (v.book.encode b.books).length = 65536 := by
    rw [v.bookLayout]
    simp only [List.length_flatMap, List.length_map, Std.Array.property,
      List.map_const', List.sum_replicate, smul_eq_mul]
    rfl
  unfold encode at bytes
  have rest := List.append_cancel_left bytes
  refine WP.spec_mono (payload_spec input c r a) ?_
  intro res h
  cases res with
  | Err e =>
    cases e <;> simp only [Slice.length, rest, List.length_append, column_size, List.length_map,
      List.length_cons, ends_size, word, wide, code, vec, ref, book, hc, hr, ha] at h; omega
  | Ok p =>
    obtain ⟨h1,h2,h3,h4,h5,h6,h7,eq⟩ := h
    rw [rest] at eq
    simp only [Slice.length, hc, hr, ha] at h1 h2 h3 h4 h5 h6 h7
    iterate 7
      obtain ⟨same, eq⟩ := List.append_inj eq (by
        simp only [column_size, List.length_map, List.length_cons, ends_size, word, wide,
          code, vec, ref, book]; assumption)
      refine ⟨same, ?_⟩
    exact eq

def represents (v : Views) (bytes : Stream) (b : Bundle) := decode v bytes = some b

theorem unique (v : Views) (a b : Bundle) (ha : Valid a) (hb : Valid b)
    (h : encode v a = encode v b) : a = b := by
  have eq := roundtrip v a ha
  rw [h, roundtrip v b hb] at eq
  exact (Option.some.inj eq).symm

#print axioms rust_payload
#print axioms directory_sound
#print axioms decode_sound
#print axioms unique
#print axioms many_spec
#print axioms lengths_spec
#print axioms regroup
#print axioms row_identity
#print axioms header_fields
#print axioms directory_roundtrip
#print axioms roundtrip
end Omnipotent.V2
