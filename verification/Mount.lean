import Page
import Bundle
open Aeneas Aeneas.Std Result omnipotent_index
namespace Omnipotent.Mount

-- The header bounds come from FV-01. One complete directory is mandatory,
-- but the searchable extent itself need not fit a 32-bit address space.
theorem cache_spec (stride clusters directory : Usize) (extent : U64)
    (hc : clusters.val ≤ 256) (hd : directory.val ≤ 2096) (he : directory.val ≤ extent.val)
    (hs : stride.val < 2^32) :
    cache_plan stride clusters directory extent ⦃ result =>
      let required := 8 + ((clusters.val+7)/8)*260
      match result with
      | none => stride.val < required + directory.val
      | some (overhead, cached) => overhead.val = required ∧ directory.val ≤ cached.val ∧
          cached.val = min extent.val (stride.val - required) ∧ overhead.val + cached.val ≤ stride.val ∧
          overhead.val + cached.val < 2^32 ⦄ := by
  simp only [cache_plan, FAN, ROOT, lift]
  step with core.num.Usize.div_ceil.spec_bounds as ⟨n, lo, hi⟩
  have count : n.val = (clusters.val+7)/8 := by scalar_tac
  step as ⟨_, _⟩
  step as ⟨_, _⟩
  step as ⟨_, _⟩
  split
  · rw [WP.spec_ok]; scalar_tac
  step as ⟨left, hl⟩
  have wide := UScalar.cast_val_mod_pow_greater_numBits_eq .U64 left
    (by cases System.Platform.numBits_eq <;> simp [*])
  have eq : (core.cmp.impls.OrdU64.min extent (UScalar.cast .U64 left)).val = min extent.val left.val := by
    rw [core.cmp.impls.OrdU64.min_val, wide]
  have cast := UScalar.cast_val_mod_pow_of_inBounds_eq .Usize
    (core.cmp.impls.OrdU64.min extent (UScalar.cast .U64 left)) (by
      rw [eq]; exact lt_of_le_of_lt (min_le_right _ _) left.bv.isLt)
  simp [cast, eq]
  scalar_tac

#print axioms cache_spec

abbrev Tile := Aeneas.Std.Array U8 128#usize

def index (lanes : Bool) (j d : Nat) := if lanes then d*16+j else j*8+d

def Copied (src dst : Tile) (rev : Bool) (n : Nat) :=
  ∀ j d : Nat, j < 16 → d < 8 → j*8+d < n → dst[index (!rev) j d]! = src[index rev j d]!

private theorem cell (src dst : Tile) (rev : Bool) (j d row col : Usize)
    (hj : j.val < 16) (hd : d.val < 8) (hr : row.val = j.val*8+d.val)
    (hc : col.val = d.val*16+j.val) (prev : Copied src dst rev row.val) :
    (if rev then do let v ← src.index_usize col; dst.update row v
     else do let v ← src.index_usize row; dst.update col v) ⦃ out =>
      Copied src out rev (row.val+1) ⦄ := by
  cases rev <;> simp only [Bool.false_eq_true, ↓reduceIte] <;>
    step with read_at as ⟨x,hx⟩ <;> step as ⟨out,he⟩ <;>
    intro a b ha hb hn <;> rw [he] <;> by_cases h : a = j.val ∧ b = d.val
  all_goals
    simp only [Copied, index, Bool.not_true, Bool.not_false, Bool.false_eq_true, ↓reduceIte] at prev ⊢
    first
    | obtain ⟨rfl,rfl⟩ := h
      rw [Std.Array.getElem!_Nat_set_eq _ _ _ _ (by scalar_tac), hx]; simp [hr,hc]
    | rw [Std.Array.getElem!_Nat_set_ne _ _ _ _ (by omega)]
      exact prev _ _ ha hb (by omega)

private theorem cols (src dst : Tile) (rev : Bool) (j d : Usize) (hj : j.val < 16)
    (hd : d.val ≤ 8) (prev : Copied src dst rev (j.val*8+d.val)) :
    transpose_tile_loop0_loop0 dst rev src j d ⦃ out => Copied src out rev ((j.val+1)*8) ⦄ := by
  rw [transpose_tile_loop0_loop0]
  split
  · step as ⟨_,_⟩
    step as ⟨row,hr⟩
    step as ⟨_,_⟩
    step as ⟨col,hc⟩
    refine WP.spec_bind (cell src dst rev j d row col hj (by scalar_tac) (by scalar_tac)
      (by scalar_tac) (by convert prev using 1; scalar_tac)) ?_
    intro next hn
    step as ⟨d', hd'⟩
    exact cols src next rev j d' hj (by scalar_tac) (by convert hn using 1; scalar_tac)
  · rw [WP.spec_ok]; convert prev using 1; scalar_tac
termination_by 8 - d.val
decreasing_by scalar_tac

private theorem tiles (src dst : Tile) (rev : Bool) (j : Usize) (hj : j.val ≤ 16)
    (prev : Copied src dst rev (j.val*8)) :
    transpose_tile_loop0 dst rev src j ⦃ out => Copied src out rev 128 ⦄ := by
  rw [transpose_tile_loop0]
  split
  · step with cols src dst rev j 0#usize (by scalar_tac) (by simp) (by simpa using prev) as ⟨next, hn⟩
    step as ⟨k,hk⟩
    exact tiles src next rev k (by scalar_tac) (by rw [hk]; exact hn)
  · rw [WP.spec_ok]; convert prev using 1; scalar_tac
termination_by 16 - j.val
decreasing_by scalar_tac

theorem tile_spec (src : Tile) (rev : Bool) :
    transpose_tile src rev ⦃ out => Copied src out rev 128 ⦄ :=
  tiles src src rev _ (by simp) (by simp [Copied])

theorem tile_roundtrip (src : Tile) : transpose_tile src false ⦃ tiled =>
    transpose_tile tiled true ⦃ out => out = src ⦄ ⦄ := by
  refine WP.spec_mono (tile_spec src false) ?_
  intro tiled f
  refine WP.spec_mono (tile_spec tiled true) ?_
  intro out g
  rw [Std.Array.eq_iff]
  apply List.ext_getElem
  · simp
  intro i hi hj
  have h : i < 128 := by simpa using hi
  have eq := (g (i/8) (i%8) (by omega) (by omega) (by omega)).trans
    (f (i/8) (i%8) (by omega) (by omega) (by omega))
  simpa [index, show i/8*8+i%8 = i by omega, Std.Array.getElem!_Nat_eq,
    getElem!_pos out.val i hi, getElem!_pos src.val i hj] using eq

-- Each complete book is 512 independent tiles. Equal tiled bytes imply
-- equal wire bytes even when the original file offsets differ.
def Tiled (v : V2.Views) (book : Books) (tiles : List Tile) :=
  ∃ raw : List Tile, raw.flatMap Std.Array.val = v.book.encode book ∧
    List.Forall₂ (fun a b => Copied a b false 128) raw tiles

private theorem untile_unique {a b t : Tile} (ha : Copied a t false 128) (hb : Copied b t false 128) :
    a = b := by
  rw [Std.Array.eq_iff]
  apply List.ext_getElem
  · simp
  intro i hi hj
  have h : i < 128 := by simpa using hi
  have eq := (ha (i/8) (i%8) (by omega) (by omega) (by omega)).symm.trans
    (hb (i/8) (i%8) (by omega) (by omega) (by omega))
  simpa [index, show i/8*8+i%8 = i by omega, Std.Array.getElem!_Nat_eq,
    getElem!_pos a.val i hi, getElem!_pos b.val i hj] using eq

theorem same_book (v : V2.Views) (a b : Books) (tiles : List Tile)
    (ha : Tiled v a tiles) (hb : Tiled v b tiles) : a = b := by
  obtain ⟨ra, ea, pa⟩ := ha
  obtain ⟨rb, eb, pb⟩ := hb
  have raw : ra = rb := by
    clear ea eb
    induction pa generalizing rb with
    | nil => cases pb; rfl
    | cons h _ ih => cases pb with
      | cons h' rest => exact congrArg₂ List.cons (untile_unique h h') (ih _ rest)
  have e : v.book.encode a = v.book.encode b := by rw [← ea, ← eb, raw]
  have da := (v.book.exactBytes _ a).mpr rfl
  rw [e, (v.book.exactBytes _ b).mpr rfl] at da
  exact (Option.some.inj da).symm

-- Interpret the masks extensionally. Soundness is one-way: a missed match
-- costs a preparation, whereas a false match would change search results.
abbrev BooksAt := Nat → Option Books
abbrev Masks := Nat → Set Nat

def Sound (atSlot : BooksAt) (m : Masks) :=
  ∀ i j, j ∈ m i → ∃ b, atSlot i = some b ∧ atSlot j = some b

theorem remove (atSlot : BooksAt) (m : Masks) (i : Nat) (ok : Sound atSlot m) :
    Sound (Function.update atSlot i none) (fun j => if j = i then ∅ else m j \ {i}) := by
  intro j k hk
  by_cases h : j = i
  · simp [h] at hk
  simp [h] at hk
  simpa [Function.update, h, hk.2] using ok j k hk.1

-- The old slot has been removed. A new slot joins either the empty set or
-- one existing group whose representative was byte-compared with it.
open scoped Classical in
theorem publish (atSlot : BooksAt) (m : Masks) (i : Nat) (book : Books) (group : Set Nat)
    (ok : Sound atSlot m) (free : atSlot i = none)
    (matchGroup : group = ∅ ∨ ∃ j, group = m j ∧ atSlot j = some book) :
    Sound (Function.update atSlot i (some book))
      (fun j => if j ∈ insert i group then insert i group else m j) := by
  have member (j : Nat) (hj : j ∈ insert i group) :
      Function.update atSlot i (some book) j = some book := by
    by_cases h : j = i
    · simp [h]
    rw [Function.update_of_ne h]
    rcases matchGroup with rfl | ⟨r, rfl, hr⟩
    · simp [h] at hj
    obtain ⟨_, he, eq⟩ := ok r j ((Set.mem_insert_iff.mp hj).resolve_left h)
    rw [hr] at he
    exact eq.trans he.symm
  intro j k hk
  dsimp only at hk
  split at hk
  · rename_i hj; exact ⟨book, member j hj, member k hk⟩
  obtain ⟨b, hj, he⟩ := ok j k hk
  have h1 : j ≠ i := by rintro rfl; simp [free] at hj
  have h2 : k ≠ i := by rintro rfl; simp [free] at he
  exact ⟨b, by rwa [Function.update_of_ne h1], by rwa [Function.update_of_ne h2]⟩

theorem reuse (atSlot : BooksAt) (m : Masks) (i j : Nat) (sound : Sound atSlot m)
    (hit : j ∈ m i) (a b : Books) (ha : atSlot i = some a) (hb : atSlot j = some b)
    (q : Query) (raw : I32) (lut : Table I8) (t : Table I32) (valid : ValidLut q a raw lut t) :
    ValidLut q b raw lut t := by
  obtain ⟨x, hi, hj⟩ := sound _ _ hit
  rw [Option.some.inj (hb.symm.trans hj), ← Option.some.inj (ha.symm.trans hi)]
  exact valid

-- A read is served wholly from the cached prefix or wholly from the file.
-- This applies to raw bytes outside the transposed book, or to the logical
-- prefix once the complete resident book has been restored by the scalar path.
def fetch {α : Type} (file : List α) (ram start n : Nat) :=
  let cached := file.take ram
  let src := if start+n ≤ cached.length then cached else file
  (src.drop start).take n

theorem prefix_read {α : Type} (file : List α) (ram start n : Nat) :
    fetch file ram start n = (file.drop start).take n := by
  unfold fetch
  dsimp only
  split
  · rename_i covered
    rw [List.length_take] at covered
    rw [List.drop_take, List.take_take, min_eq_left (by omega)]
  · rfl

-- Mount retains the complete directory before any optional accelerators.
-- Even a prefix ending in the middle of the next section gives the same
-- counts and centroid norms; no claim is made about the remaining payload.
theorem cached_directory (v : V2.Views) (b : Catalog.Bundle) (valid : V2.Valid b)
    (ram : Nat) (fits : (V2.directory v b).length ≤ ram) :
    ∃ tail, V2.parseDirectory v ((V2.encode v b).take ram) =
      some (⟨V2.header b, V2.sizes b.clusters, b.clusters.map Catalog.Cluster.norm⟩, tail) := by
  unfold V2.encode
  rw [List.take_append, List.take_of_length_le fits]
  exact ⟨_, V2.directory_roundtrip v b valid _⟩

-- Reuse shares only the raw LUT. Reapplying the *destination* bundle's
-- scale is necessary even when the bytes of both books match exactly.
theorem shared_key (atSlot : BooksAt) (m : Masks) (i : Nat) (sound : Sound atSlot m)
    (q : Query) (l : Catalog.Leaf) (hit : l.slot ∈ m i) (a : Books)
    (ha : atSlot i = some a) (hb : atSlot l.slot = some l.bundle.books)
    (raw : I32) (lut : Table I8) (t : Table I32) (valid : ValidLut q a raw lut t)
    (slot : U16) (first : U32) (bias : I64) (hs : slot.val = l.slot)
    (hBias : bias.val = dotPrefix q l.cluster.center 256 * 2^(14-l.bundle.centerBits.val))
    (j : Nat) (code : Code) :
    (V2.header l.bundle).step raw ⦃ scale =>
      pageKey ⟨slot,first,bias,scale⟩ lut j code =
        Catalog.key (Catalog.pqScore q l code) l.slot (first.val+j) ⦄ := by
  have bits : (V2.header l.bundle).book_bits.val = l.bundle.bookBits.val := by
    change l.bundle.bookBits.val % 256 = _
    exact Nat.mod_eq_of_lt (by omega)
  refine WP.spec_mono (step_spec _ _ (by rw [bits]; omega)) ?_
  intro scale hScale
  rw [bits] at hScale
  exact Page.catalog_key q l ⟨slot,first,bias,scale⟩ lut raw t
    (reuse atSlot m i _ sound hit _ _ ha hb q raw lut t valid) hs hBias hScale j code

#print axioms cached_directory
#print axioms shared_key
#print axioms same_book
#print axioms remove
#print axioms publish
#print axioms reuse
#print axioms prefix_read
#print axioms tile_spec
#print axioms tile_roundtrip
end Omnipotent.Mount
