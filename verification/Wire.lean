import Layout
open Aeneas Aeneas.Std Result omnipotent_format
namespace Omnipotent.Wire

-- Mathematical multiplication: an overflowing byte count cannot fit any slice.
theorem section_spec (input : Slice U8) (width count : Usize) :
    bundle.section input width count ⦃ res => match res with
    | .Ok (part, rest) => part.length = width.val * count.val ∧ part.val ++ rest.val = input.val
    | .Err .Size => input.length < width.val * count.val
    | _ => False ⦄ := by
  have hm := UScalar.tryMkOpt_eq .Usize (width.val * count.val)
  unfold bundle.section Usize.checked_mul core.num.checked_mul_UScalar UScalar.mul UScalar.tryMk
  cases eq : UScalar.tryMkOpt .Usize (width.val * count.val) with
  | none =>
    rw [eq] at hm
    simp [UScalar.inBounds] at hm
    have hl : input.len.val < 2^UScalarTy.Usize.numBits := input.len.bv.isLt
    rw [Slice.len_val] at hl
    rw [show Option.ofResult (ofOption (none : Option Usize) Error.integerOverflow) = none by rfl]
    simp [lift]
    exact lt_of_lt_of_le hl hm
  | some n =>
    rw [eq] at hm
    obtain ⟨hn, _⟩ := hm
    rw [show Option.ofResult (ofOption (some n) Error.integerOverflow) = some n by rfl]
    simp [lift]
    split
    · simp; scalar_tac
    step as ⟨a, b, _, _, h1, h2⟩
    simp [hn, h1, h2]
    omega

-- Contract for the unaligned, fixed-width FromBytes types used here. The
-- correspondence of these two primitive operations with zerocopy is trusted.
structure View (α : Type) where
  width : Nat
  positive : 0 < width
  encode : α → List U8
  decode : List U8 → Option α
  size : ∀ x, (encode x).length = width
  exactBytes : ∀ bytes x, decode bytes = some x ↔ bytes = encode x
  total : ∀ bytes, bytes.length = width → ∃ x, decode bytes = some x

variable {α : Type} (v : View α)

def View.readPrefix (input : List U8) : Option (α × List U8) :=
  (v.decode (input.take v.width)).map fun x => (x, input.drop v.width)

theorem read_prefix (input : List U8) (x : α) (tail : List U8) :
    v.readPrefix input = some (x, tail) ↔ input = v.encode x ++ tail := by
  constructor
  · simp only [View.readPrefix, Option.map_eq_some_iff, Prod.mk.injEq]
    rintro ⟨y, hy, rfl, rfl⟩
    rw [← (v.exactBytes _ _).mp hy, List.take_append_drop]
  · rintro rfl
    have hd := (v.exactBytes (v.encode x) x).mpr rfl
    simp [View.readPrefix, ← v.size x, hd]

-- No padding is permitted inside the 32-byte header. Integer fields are
-- already little-endian byte arrays in the extracted Header.
def headerBytes (h : bundle.Header) : List U8 :=
  h.magic.val ++ h.clusters.val ++ h.articles.val ++ h.model.val ++ h.quantizer.val ++
    [h.center_bits, h.book_bits, h.article_offset_bytes, h.reserved]

theorem header_size (h : bundle.Header) : (headerBytes h).length = 32 := by
  simp [headerBytes, h.magic.property, h.clusters.property, h.articles.property,
    h.model.property, h.quantizer.property]

-- Model read_from_prefix followed by the actual extracted header validator.
def parseHeader (wire : View bundle.Header) (input : List U8) :=
  match wire.readPrefix input with
  | none => ok (core.result.Result.Err record.RecordError.Size)
  | some (h, _) => h.validate

theorem header_spec (wire : View bundle.Header) (layout : wire.encode = headerBytes)
    (input : List U8) : parseHeader wire input ⦃ res => match res with
    | .Ok h => Layout.Valid h ∧ ∃ tail, input = headerBytes h ++ tail
    | .Err .Size => input.length < 32
    | .Err .Version => ∃ h tail, input = headerBytes h ++ tail ∧ ¬Layout.Version h
    | .Err .Invalid => ∃ h tail, input = headerBytes h ++ tail ∧ Layout.Version h ∧ ¬Layout.Valid h
    | _ => False ⦄ := by
  unfold parseHeader
  cases hp : wire.readPrefix input with
  | none =>
    rw [WP.spec_ok]
    by_contra bound
    have fit : wire.width ≤ input.length := by
      obtain ⟨sample, _⟩ := wire.total (List.replicate wire.width 0#u8) (by simp)
      have w := wire.size sample
      rw [layout, header_size] at w
      omega
    obtain ⟨h, hd⟩ := wire.total (input.take wire.width) (by simp [fit])
    simp [View.readPrefix, hd] at hp
  | some pair =>
    obtain ⟨h, tail⟩ := pair
    rw [read_prefix, layout] at hp
    refine WP.spec_mono (Layout.validate_spec h) ?_
    intro res hr
    cases res with
    | Ok out => exact ⟨hr.1 ▸ hr.2, tail, by rw [hr.1]; exact hp⟩
    | Err e => cases e <;> simp only at hr ⊢ <;> exact ⟨h, tail, hp, hr⟩

theorem header_roundtrip (wire : View bundle.Header) (layout : wire.encode = headerBytes)
    (h : bundle.Header) (valid : Layout.Valid h) (tail : List U8) :
    parseHeader wire (headerBytes h ++ tail) ⦃ res => res = .Ok h ⦄ := by
  have hp := (read_prefix wire (headerBytes h ++ tail) h tail).mpr (by rw [layout])
  unfold parseHeader
  rw [hp]
  refine WP.spec_mono (Layout.validate_spec h) ?_
  intro res hr
  cases res with
  | Ok out => rw [hr.1]
  | Err e => cases e <;> simp only at hr <;> grind [Layout.Valid]

-- A typed array view cannot consume bytes belonging to the next section.
theorem array_roundtrip (input : Slice U8) (width count : Usize) (xs : List α)
    (tail : List U8) (hw : width.val = v.width) (hc : count.val = xs.length)
    (bytes : input.val = xs.flatMap v.encode ++ tail) :
    bundle.section input width count ⦃ res => match res with
    | .Ok (part, rest) => part.val = xs.flatMap v.encode ∧ rest.val = tail
    | .Err _ => False ⦄ := by
  have size : (xs.flatMap v.encode).length = width.val * count.val := by
    simp [hw, hc, v.size, Nat.mul_comm]
  refine WP.spec_mono (section_spec input width count) ?_
  intro res h
  cases res with
  | Err e =>
    cases e <;> simp [Slice.length, bytes, size] at h
  | Ok pair =>
    obtain ⟨part, rest⟩ := pair
    obtain ⟨len, eq⟩ := h
    rw [bytes] at eq
    have same : part.val.length = (xs.flatMap v.encode).length := len.trans size.symm
    exact List.append_inj eq same

-- Follow one extracted `section(...)?` on the success path. On the error
-- path accumulate the lengths of all preceding columns to prove truncation.
local macro "consume" x:ident eq:ident : tactic => `(tactic| (
  step with section_spec as ⟨r, hr⟩
  cases r
  case Err e =>
    cases e <;> simp at hr
    step*
    simp_all [bundle.DIMENSIONS, bundle.SUBVECTORS, bundle.BOOK_BYTES]
    all_goals omega
  rename_i p
  obtain ⟨$x, rest⟩ := p
  obtain ⟨len, $eq⟩ := hr
  have lengths := congrArg List.length $eq
  rw [List.length_append] at lengths
  step as ⟨cf, hcf⟩
  rw [hcf]
  dsimp only [lift]))

theorem payload_spec (input : Slice U8) (clusters rows offsets : Usize) :
    bundle.payload input clusters rows offsets ⦃ res => match res with
    | .Ok p => p.centroids.length = 256 * clusters.val ∧ p.books.length = 65536 ∧
        p.codes.length = 32 * rows.val ∧ p.vectors.length = 256 * rows.val ∧
        p.norms.length = 4 * rows.val ∧ p.passages.length = 16 * rows.val ∧
        p.offsets.length = 8 * offsets.val ∧
        p.centroids.val ++ (p.books.val ++ (p.codes.val ++ (p.vectors.val ++ (p.norms.val ++
          (p.passages.val ++ (p.offsets.val ++ p.articles.val)))))) = input.val
    | .Err .Size => input.length < 256 * clusters.val + 65536 + 308 * rows.val + 8 * offsets.val
    | _ => False ⦄ := by
  unfold bundle.payload
  rw [show UScalar.cast .Usize bundle.PASSAGE_BYTES = 16#usize by
    ext; cases System.Platform.numBits_eq <;> simp [bundle.PASSAGE_BYTES, *]]
  consume centers e1
  consume book e2
  consume codes e3
  consume vectors e4
  consume norms e5
  consume refs e6
  consume offsets' e7
  simp_all [bundle.DIMENSIONS, bundle.SUBVECTORS, bundle.BOOK_BYTES]

#print axioms payload_spec
#print axioms header_size
#print axioms header_spec
#print axioms header_roundtrip
#print axioms read_prefix
#print axioms array_roundtrip
#print axioms section_spec
end Omnipotent.Wire
