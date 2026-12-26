import Arithmetic
open Aeneas Aeneas.Std Result omnipotent_format omnipotent_format.bundle
namespace Omnipotent.Layout

-- The semantic boundary starts after zerocopy has read the 32-byte prefix.
def clusters (h : Header) := (core.num.U32.from_le_bytes h.clusters).val
def articles (h : Header) := (core.num.U32.from_le_bytes h.articles).val

def Version (h : Header) : Prop :=
  -- Inner OMNIPQ8\0 search header, not the outer OMNIBIN envelope.
  h.magic = Std.Array.make 8#usize [79#u8, 77#u8, 78#u8, 73#u8, 80#u8, 81#u8, 56#u8, 0#u8] ∧
  h.quantizer = Std.Array.make 4#usize [80#u8, 81#u8, 56#u8, 73#u8] ∧ h.article_offset_bytes.val = 8

def Valid (h : Header) : Prop := Version h ∧ clusters h ≤ 256 ∧ h.center_bits.val ≤ 14 ∧
  h.book_bits.val ≤ 14 ∧ h.reserved.val = 0

private theorem roundtrip (x : U32) : core.num.U32.from_le_bytes (core.num.U32.to_le_bytes x) = x := by
  rw [UScalar.eq_equiv_bv_eq, BitVec.toNat_eq]
  change (BitVec.fromLEBytes ((core.num.U32.to_le_bytes x).val.map U8.bv)).toNat = x.bv.toNat
  have hb : (core.num.U32.to_le_bytes x).val.map U8.bv = x.bv.toLEBytes := by
    simp [core.num.U32.to_le_bytes, Std.Array.from_val, List.map_map, Function.comp_def]
  exact (congrArg (fun l => (BitVec.fromLEBytes l).toNat) hb).trans
    (congrArg BitVec.toNat (BitVec.fromLEBytes_toLEBytes (by decide) x.bv))

theorem from_tag_spec (c a : U32) (tag : Aeneas.Std.Array U8 8#usize) (x y : U8) :
    Header.from_tag c a tag x y ⦃ h => h.model = tag ∧ clusters h = c.val ∧ articles h = a.val ∧
      h.center_bits = x ∧ h.book_bits = y ∧
      (Valid h ↔ c.val ≤ 256 ∧ x.val ≤ 14 ∧ y.val ≤ 14) ⦄ := by
  simp [Header.from_tag, lift, Valid, Version, MAGIC, clusters, articles, roundtrip]

theorem regroup_spec (old : Header) (ho : Valid old) (c a : U32) (x y : U8) :
    old.regroup c a x y ⦃ h => h.model = old.model ∧ clusters h = c.val ∧ articles h = a.val ∧
      h.center_bits = x ∧ h.book_bits = y ∧
      (Valid h ↔ c.val ≤ 256 ∧ x.val ≤ 14 ∧ y.val ≤ 14) ⦄ := by
  obtain ⟨hv, _, _, _, hz⟩ := ho
  simp [Header.regroup, lift, Valid, clusters, articles, roundtrip, hz]
  exact fun _ _ _ => hv

@[step] private theorem cluster_spec (h : Header) :
    Header.impl.clusters h ⦃ n => n.val = clusters h ⦄ := by
  simp [Header.impl.clusters, clusters, lift]

@[step] private theorem count_spec (h : Header) :
    h.article_count ⦃ n => n.val = articles h ⦄ := by simp [Header.article_count, articles]

@[step] private theorem unequal {n : Usize} (a b : Aeneas.Std.Array U8 n) :
    core.array.equality.PartialEqArray.ne core.cmp.PartialEqU8 a b ⦃ v => v ↔ a ≠ b ⦄ := by
  unfold core.array.equality.PartialEqArray.ne
  have e := core.slice.cmp.PartialEqSlice.eq_homo_spec core.cmp.PartialEqU8 a.to_slice b.to_slice
    (by intro x y; simp)
  have equiv : core.array.equality.PartialEqArray.eq core.cmp.PartialEqU8 a b =
      core.slice.cmp.PartialEqSlice.eq core.cmp.PartialEqU8 a.to_slice b.to_slice := by
    simp [core.array.equality.PartialEqArray.eq, core.slice.cmp.PartialEqSlice.eq,
      Std.Array.to_slice, Slice.length]
  rw [equiv]
  refine WP.spec_bind (k := fun b : Bool => ok (decide (¬ b))) e ?_
  intro x hx
  simp [hx, Slice.eq_iff, Std.Array.eq_iff]

theorem validate_spec (h : Header) : h.validate ⦃ res => match res with
    | .Ok out => out = h ∧ Valid h
    | .Err .Version => ¬Version h
    | .Err .Invalid => Version h ∧ ¬Valid h
    | _ => False ⦄ := by
  unfold Header.validate
  step as ⟨badMagic, hm⟩
  split
  · simp [Version, MAGIC] at *; grind
  step as ⟨badQuantizer, hq⟩
  split
  · simp [Version, MAGIC] at *; grind
  split
  · simp [Version, MAGIC] at *; grind
  step as ⟨c, hc⟩
  simp [MAGIC, Valid, Version] at *
  split_ifs <;> simp <;> grind

-- A validated header discharges both Q14 shift preconditions from FV-02.
theorem validated_scales (h : Header) : h.validate ⦃ res => match res with
    | .Err _ => True
    | .Ok out => ∀ x : I32,
        (out.bias x ⦃ r => r.val = x.val * 2^(14 - out.center_bits.val) ⦄) ∧
        (out.step x ⦃ r => r.val = x.val * 2^(14 - out.book_bits.val) ⦄) ⦄ := by
  refine WP.spec_mono (validate_spec h) ?_
  intro res hr
  cases res with
  | Err _ => trivial
  | Ok out =>
    obtain ⟨rfl, _, _, hx, hy, _⟩ := hr
    exact fun x => ⟨bias_spec _ x hx, step_spec _ x hy⟩

-- Start each section at the end of the previous one, in natural-number bytes.
def dirSize (h : Header) := ((36 + 8 * clusters h + 15) / 16) * 16
def books (d : Directory) := dirSize d.header + 256 * clusters d.header
def codes (d : Directory) := books d + 65536
def vectors (d : Directory) := codes d + 32 * d.rows.val
def norms (d : Directory) := vectors d + 256 * d.rows.val
def passages (d : Directory) := norms d + 4 * d.rows.val
def offsets (d : Directory) := passages d + 16 * d.rows.val
def arena (d : Directory) := offsets d + 8 * (articles d.header + 1)

@[step] theorem padding_spec (h : Header) :
    h.padding ⦃ p => 36 + 8 * clusters h + p.val = dirSize h ∧ p.val < 16 ⦄ := by
  unfold Header.padding dirSize
  step*
  omega

@[step] theorem directory_spec (h : Header) (hc : clusters h ≤ 256) :
    h.directory_len ⦃ n => n.val = dirSize h ∧ n.val ≤ 2096 ∧ n.val % 16 = 0 ⦄ := by
  simp only [Header.directory_len, HEADER_BYTES]
  step*
  unfold dirSize at *
  omega

@[step] theorem books_spec (d : Directory) (hc : clusters d.header ≤ 256) :
    d.books_offset ⦃ n => n.val = books d ∧ n.val ≤ 67632 ⦄ := by
  simp only [Directory.books_offset, DIMENSIONS]
  step*
  unfold books
  omega

@[step] theorem codes_spec (d : Directory) (hc : clusters d.header ≤ 256) :
    d.codes_offset ⦃ n => n.val = codes d ∧ n.val ≤ 133168 ⦄ := by
  simp only [Directory.codes_offset, BOOK_BYTES]
  step*
  unfold codes
  omega

@[step] theorem vectors_spec (d : Directory) (hc : clusters d.header ≤ 256) (hr : d.rows.val < 2^32) :
    d.vectors_offset ⦃ n => n.val = vectors d ∧ n.val < 2^38 ⦄ := by
  simp only [Directory.vectors_offset, SUBVECTORS]
  step*
  unfold vectors
  scalar_tac

@[step] theorem norms_spec (d : Directory) (hc : clusters d.header ≤ 256) (hr : d.rows.val < 2^32) :
    d.norms_offset ⦃ n => n.val = norms d ∧ n.val < 2^41 ⦄ := by
  simp only [Directory.norms_offset, DIMENSIONS]
  step*
  unfold norms
  scalar_tac

@[step] theorem passages_spec (d : Directory) (hc : clusters d.header ≤ 256) (hr : d.rows.val < 2^32) :
    d.index_end ⦃ n => n.val = passages d ∧ n.val < 2^42 ⦄ := by
  unfold Directory.index_end
  step*
  unfold passages
  scalar_tac

theorem pair_spec (d : Directory) (id : U32) (hc : clusters d.header ≤ 256) (hr : d.rows.val < 2^32) :
    d.article_pair_offset id ⦃ res => match res with
    | .Err .Invalid => articles d.header ≤ id.val
    | .Ok pos => id.val < articles d.header ∧ pos.val = offsets d + 8 * id.val ∧
        pos.val + 16 ≤ arena d ∧ arena d < 2^64
    | _ => False ⦄ := by
  simp only [Directory.article_pair_offset, PASSAGE_BYTES]
  step
  split
  · simp; scalar_tac
  · simp only [lift]
    step*
    unfold arena offsets
    scalar_tac

-- A streaming reader knows only the local pair, not the intermediate neighbours.
def LocalRange (d : Directory) (i a b len : Nat) :=
  i < articles d.header ∧ a < b ∧ (i = 0 → a = 0) ∧ arena d + b ≤ len ∧
  (i + 1 = articles d.header → arena d + b = len)

private theorem checked (x y : U64) : match U64.checked_add x y with
    | some z => z.val = x.val + y.val
    | none => 2^64 ≤ x.val + y.val := by
  have h := UScalar.add_equiv x y
  simp only [U64.checked_add, core.num.checked_add_UScalar, Option.ofResult]
  split at h <;> simp_all [UScalar.inBounds]

theorem range_spec (d : Directory) (id : U32) (a b len : U64)
    (hc : clusters d.header ≤ 256) (hr : d.rows.val < 2^32) :
    d.checked_range id a b len ⦃ res => match res with
    | .Ok span => LocalRange d id.val a.val b.val len.val ∧
        span.start.val = arena d + a.val ∧ span.end.val = arena d + b.val
    | .Err _ => ¬LocalRange d id.val a.val b.val len.val ⦄ := by
  unfold Directory.checked_range
  step with pair_spec as ⟨res, hp⟩
  cases res with
  | Err e =>
    cases e <;> simp at hp
    step*
    simp [res_post, LocalRange, hp]
  | Ok pair =>
    simp only at hp
    obtain ⟨hi, he, hpair, ha⟩ := hp
    step as ⟨cf, hcf⟩
    rw [hcf]
    simp only [lift]
    step as ⟨count, hcount⟩
    step as ⟨delta, hd, _⟩
    step as ⟨n, hn⟩
    step as ⟨width, hw⟩
    have hbase : pair.val + width.val = arena d := by
      simp at hn
      unfold arena
      omega
    step as ⟨base, hb⟩
    have hlen : len.val < 2^64 := len.bv.isLt
    have hsum := checked base b
    step*
    all_goals try unfold LocalRange; scalar_tac
    all_goals
      cases hopt : base.checked_add b <;> simp only [hopt, core.option.Option.ok_or] at hsum ⊢
      all_goals simp [core.result.Result.Insts.CoreOpsTry.branch,
        core.result.Result.Insts.CoreOpsTry_traitFromResidualResult.from_residual,
        core.convert.FromSame.from]
      all_goals step*
      all_goals unfold LocalRange; scalar_tac

theorem slice_spec (bytes : Slice U8) (a b : U64) :
    article_slice bytes a b ⦃ res => match res with
    | .Ok s => a.val < b.val ∧ b.val ≤ bytes.length ∧ s.val = bytes.val.slice a.val b.val
    | .Err .Size => ¬ (a.val < b.val ∧ b.val ≤ bytes.length)
    | _ => False ⦄ := by
  have hlen : bytes.len.val < 2^UScalarTy.Usize.numBits := bytes.len.bv.isLt
  rw [Slice.len_val] at hlen
  have hw : (UScalar.cast .U64 bytes.len).val = bytes.length := by
    rw [UScalar.cast_val_mod_pow_greater_numBits_eq, Slice.len_val]
    cases System.Platform.numBits_eq <;> simp [*]
  unfold article_slice
  split
  · simp; scalar_tac
  step as ⟨n, hn⟩
  split
  · simp; scalar_tac
  have hab : a.val < b.val := by scalar_tac
  have hb : b.val ≤ bytes.length := by scalar_tac
  have he := UScalar.cast_val_mod_pow_of_inBounds_eq .Usize b (hb.trans_lt hlen)
  have ha := UScalar.cast_val_mod_pow_of_inBounds_eq .Usize a (hab.trans (hb.trans_lt hlen))
  step*

-- For an accepted pair, the two readers select the same bytes, assuming the
-- in-memory arena is exactly the file suffix and both decode the same pair.
theorem reader_agreement (d : Directory) (id : U32) (a b len : U64)
    (hc : clusters d.header ≤ 256) (hr : d.rows.val < 2^32)
    (file bytes : Slice U8) (hl : len.val = file.length)
    (hs : bytes.val = file.val.drop (arena d)) (hv : LocalRange d id.val a.val b.val len.val) :
    d.checked_range id a b len ⦃ res => match res with
    | .Ok span => article_slice bytes a b ⦃ mem => match mem with
      | .Ok s => s.val = file.val.slice span.start.val span.end.val
      | _ => False ⦄
    | _ => False ⦄ := by
  refine WP.spec_mono (range_spec d id a b len hc hr) ?_
  intro res h
  cases res with
  | Err _ => exact (h hv).elim
  | Ok span =>
    obtain ⟨_, hstart, hend⟩ := h
    have bound : b.val ≤ bytes.length := by
      change b.val ≤ bytes.val.length
      rw [hs, List.length_drop]
      have he := hv.2.2.2.1
      change len.val = file.val.length at hl
      omega
    refine WP.spec_mono (slice_spec bytes a b) ?_
    intro mem hm
    cases mem with
    | Err e => cases e <;> simp_all [hv.2.1]
    | Ok s =>
      obtain ⟨_, _, he⟩ := hm
      simp [he, hs, hstart, hend, List.slice, List.drop_drop, Nat.add_sub_add_left]

section Boundaries
variable {T : Type} [Inhabited T]

-- Numeric interpretation of the generic Rust comparisons (u32/u64 LE).
structure Numeric (ord : core.cmp.Ord T) (val : T → Nat) : Prop where
  le : ∀ x y, ord.partialOrdInst.le x y ⦃ b => b ↔ val x ≤ val y ⦄
  ge : ∀ x y, ord.partialOrdInst.ge x y ⦃ b => b ↔ val y ≤ val x ⦄
  ne : ∀ x y, ord.eqInst.partialEqInst.ne x y ⦃ b => b ↔ val x ≠ val y ⦄

def Ordered (val : T → Nat) (xs : Slice T) (empty : Bool) (n : Nat) : Prop :=
  ∀ j : Nat, 0 < j → j < n → val xs.val[j-1]! ≤ val xs.val[j]! ∧
    (empty = false → val xs.val[j-1]! < val xs.val[j]!)

private theorem ordered_succ (val : T → Nat) (xs : Slice T) (empty : Bool) (n : Nat) (hn : 0 < n) :
    Ordered val xs empty (n+1) ↔ Ordered val xs empty n ∧ val xs.val[n-1]! ≤ val xs.val[n]! ∧
      (empty = false → val xs.val[n-1]! < val xs.val[n]!) := by
  constructor
  · intro h; exact ⟨fun j hj hj' => h j hj (by omega), h n hn (by omega)⟩
  · rintro ⟨h, last⟩ j hj hj'
    by_cases e : j = n
    · subst j; exact last
    · exact h j hj (by omega)

private theorem ordered_loop (ord : core.cmp.Ord T) (val : T → Nat)
    (num : Numeric ord val) (xs : Slice T) (empty valid : Bool) (i : Usize)
    (hi : 0 < i.val) (hle : i.val ≤ xs.length) (ho : valid ↔ Ordered val xs empty i.val) :
    boundaries_loop empty ord xs valid i ⦃ res => match res with
    | .Ok last => Ordered val xs empty xs.length ∧ last = xs.val[xs.length-1]!
    | .Err .Invalid => ¬Ordered val xs empty xs.length
    | _ => False ⦄ := by
  rw [boundaries_loop]
  split
  · have hlt : i.val < xs.length := by scalar_tac
    step as ⟨j, hj, _⟩
    step as ⟨prev, hp⟩
    step as ⟨x, hx⟩
    have hp' : prev = xs.val[i.val-1]! := by
      rw [← hj, getElem!_pos xs.val j.val (show j.val < xs.length by omega)]
      exact hp
    have hx' : x = xs.val[i.val]! := by rw [getElem!_pos xs.val i.val hlt]; exact hx
    split
    · have le := num.le prev x
      step with le as ⟨b, hb⟩
      step as ⟨next, hn⟩
      refine ordered_loop ord val num xs empty (valid && b) next (by omega) (by omega) ?_
      rw [hn, ordered_succ _ _ _ _ hi, Bool.and_eq_true, ho, hb, hp', hx']
      simp_all
    · have ge := num.ge prev x
      step with ge as ⟨b, hb⟩
      rw [hp', hx'] at hb
      split
      · simp only [WP.spec_ok]; intro all
        exact (not_le_of_gt ((all _ hi hlt).2 (by simp_all))) (hb.mp (by assumption))
      · step as ⟨next, hn⟩
        refine ordered_loop ord val num xs empty valid next (by omega) (by omega) ?_
        rw [hn, ordered_succ _ _ _ _ hi, ho]
        grind
  · have e : i.val = xs.length := by scalar_tac
    rw [e] at ho
    split
    · step*
      refine ⟨ho.mp (by assumption), ?_⟩
      rw [getElem!_pos xs.val _ (show xs.length - 1 < xs.length by omega)]
      simpa only [i3_post, Slice.len_val] using t_post
    · simp [← ho, *]
termination_by xs.length - i.val
decreasing_by all_goals scalar_tac

def TableValid (val : T → Nat) (xs : Slice T) (empty : Bool) : Prop :=
  0 < xs.length ∧ val xs.val[0]! = 0 ∧ Ordered val xs empty xs.length

theorem boundaries_spec (copy : core.marker.Copy T) (ord : core.cmp.Ord T)
    (zero : core.default.Default T) (val : T → Nat) (num : Numeric ord val)
    (hz : zero.default ⦃ x => val x = 0 ⦄) (xs : Slice T) (empty : Bool) :
    boundaries empty copy ord zero xs ⦃ res => match res with
    | .Ok last => TableValid val xs empty ∧ last = xs.val[xs.length-1]!
    | .Err .Invalid => ¬TableValid val xs empty
    | _ => False ⦄ := by
  unfold boundaries
  step as ⟨isEmpty, he⟩
  split
  · simp [TableValid]; grind
  have hlen : 0 < xs.length := by grind
  step as ⟨x, hx⟩
  have hx' : x = xs.val[0]! := by rw [getElem!_pos xs.val 0 hlen]; exact hx
  step with hz as ⟨z, hz'⟩
  have ne_spec := num.ne x z
  step with ne_spec as ⟨ne, hn⟩
  rw [hx', hz'] at hn
  split
  · simp [TableValid]; grind
  have h0 : val xs.val[0]! = 0 := by grind
  have hs := ordered_loop ord val num xs empty true 1#usize (by simp) (by simpa)
    (by simp [Ordered]; omega)
  refine WP.spec_mono hs ?_
  intro res hr
  cases res with
  | Ok _ => simpa only [TableValid, hlen, h0, true_and] using hr
  | Err e => cases e <;> simp_all [TableValid]

-- A table accepted in strict mode, with the sentinel checked against the
-- arena length by the full reader, supplies the streaming reader's local rule.
theorem table_pair (d : Directory) (xs : Slice T) (val : T → Nat) (id len : Nat)
    (h : TableValid val xs false) (hn : xs.length = articles d.header + 1)
    (hf : arena d + val xs.val[articles d.header]! = len) (hi : id < articles d.header) :
    LocalRange d id (val xs.val[id]!) (val xs.val[id+1]!) len := by
  have adj (i : Nat) (hlt : i < articles d.header) : val xs.val[i]! < val xs.val[i+1]! := by
    exact (h.2.2 (i+1) (by omega) (by omega)).2 rfl
  have bound (j : Nat) (hj : id + 1 ≤ j) (hu : j ≤ articles d.header) :
      val xs.val[id+1]! ≤ val xs.val[j]! := by
    induction j, hj using Nat.le_induction with
    | base => exact le_rfl
    | succ i _ ih => exact le_trans (ih (by omega)) (adj i (by omega)).le
  refine ⟨hi, adj id hi, ?_, ?_, ?_⟩
  · intro he; rw [he]; exact h.2.1
  · rw [← hf]; exact Nat.add_le_add_left (bound _ hi le_rfl) _
  · intro he; rw [he]; exact hf

end Boundaries

#print axioms validated_scales
#print axioms table_pair
#print axioms from_tag_spec
#print axioms regroup_spec
#print axioms validate_spec
#print axioms padding_spec
#print axioms directory_spec
#print axioms books_spec
#print axioms codes_spec
#print axioms vectors_spec
#print axioms norms_spec
#print axioms passages_spec
#print axioms pair_spec
#print axioms range_spec
#print axioms slice_spec
#print axioms reader_agreement
#print axioms boundaries_spec

end Omnipotent.Layout
