import Arithmetic
open Aeneas Aeneas.Std Result omnipotent_format.bundle
namespace Omnipotent

abbrev Table (α : Type) := Aeneas.Std.Array (Aeneas.Std.Array α 256#usize) 32#usize
abbrev Books := Table (Bytes 8#usize)
abbrev Query := Bytes 256#usize

-- The reference uses unbounded integers and indices into the original query.
def exactEntry (q : Query) (books : Books) (r c : Nat) : Int :=
  ∑ j ∈ Finset.range 8, (books[r]!)[c]!.val[j]!.val * q.val[r * 8 + j]!.val

def BlockMatches (q : Query) (r : Nat) (b : Bytes 8#usize) (n : Nat) : Prop :=
  ∀ j < n, b.val[j]! = q.val[r * 8 + j]!

private theorem subDim : SUB_DIM ⦃ d => d.val = 8 ⦄ := by
  have h : SUB_DIM = ok 8#usize := by unfold SUB_DIM DIMENSIONS SUBVECTORS; rfl
  rw [h]; simp

private theorem block_spec (q : Query) (r : Usize) (hr : r.val < 32) :
    query_block q r ⦃ b => BlockMatches q r.val b 8 ⦄ := by
  unfold query_block
  step with subDim as ⟨dim, hd⟩
  step*
  have len : s.len = 8#usize := by scalar_tac
  have h : core.array.TryFromSharedArraySlice.try_from 8#usize s =
      ok (.Ok (Std.Array.from s.val (by scalar_tac))) := by
    simp only [core.array.TryFromSharedArraySlice.try_from, len, _root_.dite_true]
  have hs : core.array.TryFromSharedArraySlice.try_from 8#usize s ⦃ x =>
      x = .Ok (Std.Array.from s.val (by scalar_tac)) ⦄ := by rw [h]; simp
  step with hs as ⟨block, hb⟩
  rw [hb]
  have hm : BlockMatches q r.val (Std.Array.from s.val (by scalar_tac)) 8 := by
    intro j hj
    rw [Std.Array.from_val, s_post, List.getElem!_slice _ _ _ _ (by scalar_tac)]
    simp [start_post, hd]
  exact (WP.spec_ok _ (p := fun b : Bytes 8#usize => BlockMatches q r.val b 8)).mpr hm

theorem mk_spec (x : Int) (h : -2147483648 ≤ x ∧ x < 2147483648) :
    IScalar.tryMk .I32 x ⦃ r => r.val = x ⦄ := by
  have hc : IScalar.check_bounds .I32 x := by
    rw [IScalar.check_bounds_eq_inBounds]
    exact h
  simp only [IScalar.tryMk, IScalar.tryMkOpt, hc, _root_.dite_true, Result.ofOption]
  simp

private theorem abs_spec (x : I32) (hx : |x.val| ≤ 131072) :
    core.num.I32.abs x ⦃ r => r.val = |x.val| ⦄ := by
  apply mk_spec; have := abs_nonneg x.val; omega

-- The rounded-up reciprocal adds less than one unit in the last place of
-- the dividend. Multiplying through by k avoids reasoning about fractions.
private theorem reciprocal_exact (n k : Int) (hn : 0 ≤ n) (hm : n ≤ 264000)
    (hk : LutStep k) :
    n * (4294967295 / k + 1) / 4294967296 = n / k := by
  have pos : 0 < k := hk.1
  have nz := ne_of_gt pos
  have lo := Int.ediv_mul_le n nz
  have hi : n + 1 ≤ (n / k + 1) * k := by
    have := Int.lt_mul_ediv_self_add (x := n) pos
    rw [add_mul, one_mul, mul_comm (n / k)]; omega
  have rlo : 4294967296 ≤ (4294967295 / k + 1) * k := by
    have := Int.lt_mul_ediv_self_add (x := 4294967295) pos
    rw [add_mul, one_mul, mul_comm (4294967295 / k)]; omega
  have rhi : (4294967295 / k + 1) * k ≤ 4294967295 + k := by
    rw [add_mul, one_mul]; exact add_le_add_left (Int.ediv_mul_le _ nz) _
  apply le_antisymm
  · rw [Int.ediv_le_iff_le_mul (by decide)]
    apply lt_of_mul_lt_mul_right _ pos.le
    have small : n * k < 4294967296 := by
      have := mul_le_mul hm hk.2 pos.le (by decide); omega
    nlinarith only [hi, hn, small, mul_le_mul_of_nonneg_left rhi hn]
  · rw [Int.le_ediv_iff_mul_le (by decide)]
    apply le_of_mul_le_mul_right _ pos
    nlinarith only [lo, mul_le_mul_of_nonneg_left rlo hn]

theorem entry_spec (v k : I32) (hv : |v.val| ≤ 131072) (hk : LutStep k.val)
    (hc : |v.val| ≤ 127 * k.val) :
    lut_entry v k ⦃ r => r.val = (v.val + k.val / 2) / k.val ⦄ := by
  have h := lut_entry_bounds _ _ hv hk hc
  rw [abs_le] at hv hc
  have pos : 0 < k.val := hk.1
  have kr := hk.2
  have lower := Int.ediv_nonneg (by decide : (0 : Int) ≤ 4294967295) pos.le
  have upper : 4294967295 / k.val ≤ 4294967295 := by
    rw [Int.ediv_le_iff_le_mul pos]; omega
  simp only [lut_entry, lift]
  step as ⟨div, hd⟩
  simp at hd
  rw [Int.tdiv_eq_ediv_of_nonneg (by decide)] at hd
  step as ⟨recip, hr⟩
  step as ⟨half, he⟩
  rw [Int.tdiv_eq_ediv_of_nonneg (by omega)] at he
  step as ⟨num, hn⟩
  step as ⟨offset, ho⟩
  step as ⟨n, en⟩
  have low : 0 ≤ n.val := by omega
  have high : n.val ≤ 264000 := by omega
  have := mul_nonneg low (show 0 ≤ recip.val by omega)
  have := mul_le_mul high (show recip.val ≤ 4294967296 by omega) (by omega) (by decide)
  step*
  simp at i6_post
  have exactDiv := reciprocal_exact n.val k.val low high hk
  rw [en, hn, ho, he, Int.add_mul_ediv_right _ _ (ne_of_gt pos)] at exactDiv
  simp only [IScalar.cast_val_eq, i8_post, i7_post, i6_post, hr, hd, en, hn, ho, he,
    Int.shiftRight_eq_div_pow]
  norm_num at exactDiv ⊢
  rw [exactDiv, add_sub_cancel_right]
  apply Int.bmod_eq_of_le <;> norm_num <;> omega

-- Row-major prefixes let both passes share the same write invariant.
def Through (n : Nat) (P : Nat → Nat → Prop) :=
  ∀ r c : Nat, r < 32 → c < 256 → r * 256 + c < n → P r c

private theorem extend {n : Nat} {P : Nat → Nat → Prop} {r c : Nat}
    (hc : c < 256) (hn : n = r * 256 + c) (prev : Through n P) (next : P r c) :
    Through (n + 1) P := by
  intro i j hi hj hij
  by_cases h : i * 256 + j < n
  · exact prev i j hi hj h
  · have : i = r := by omega
    have : j = c := by omega
    subst i j
    exact next

private theorem write_cell {α : Type} [Inhabited α] (t : Table α) (r c : Usize) (x : α)
    (hr : r.val < 32) (hc : c.val < 256) (P : Nat → Nat → α → Prop)
    (prev : Through (r.val * 256 + c.val) (fun i j => P i j (t[i]!)[j]!))
    (next : P r.val c.val x) :
    let out := t.set r ((t[r.val]!).set c x)
    Through (r.val * 256 + c.val + 1) (fun i j => P i j (out[i]!)[j]!) := by
  dsimp only
  refine extend (r := r.val) hc rfl ?_ ?_
  · intro i j hi hj hij
    by_cases e : r.val = i
    · subst i
      rw [Std.Array.getElem!_Nat_set_eq _ _ _ _ ⟨rfl, by scalar_tac⟩,
          Std.Array.getElem!_Nat_set_ne _ _ _ _ (by omega)]
      exact prev _ _ hi hj hij
    · rw [Std.Array.getElem!_Nat_set_ne _ _ _ _ e]
      exact prev _ _ hi hj hij
  · rw [Std.Array.getElem!_Nat_set_eq _ _ _ _ ⟨rfl, by scalar_tac⟩,
        Std.Array.getElem!_Nat_set_eq _ _ _ _ ⟨rfl, by scalar_tac⟩]
    exact next

structure Built (q : Query) (books : Books) (n : Nat) (t : Table I32) (p : I32) : Prop where
  cells : Through n fun i j => (t[i]!)[j]!.val = exactEntry q books i j
  range : 0 ≤ p.val ∧ p.val ≤ 131072
  upper : Through n fun i j => |exactEntry q books i j| ≤ p.val
  least : ∀ m : Int, 0 ≤ m → Through n (fun i j => |exactEntry q books i j| ≤ m) → p.val ≤ m

private theorem advance {q : Query} {books : Books} {r c : Usize} {t : Table I32} {p : I32}
    (hr : r.val < 32) (hc : c.val < 256) (prev : Built q books (r.val * 256 + c.val) t p)
    (v p' : I32) (hv : v.val = exactEntry q books r.val c.val) (hb : |v.val| ≤ 131072)
    (hp : p'.val = max p.val |v.val|) :
    Built q books (r.val * 256 + c.val + 1) (t.set r ((t[r.val]!).set c v)) p' := by
  constructor
  · exact write_cell t r c v hr hc (fun i j x => x.val = exactEntry q books i j) prev.cells hv
  · have := prev.range; omega
  · refine extend (r := r.val) hc rfl ?_ ?_
    · intro i j hi hj h; exact (prev.upper i j hi hj h).trans (hp.symm ▸ le_max_left _ _)
    · rw [← hv, hp]; exact le_max_right _ _
  · intro m hm hall
    rw [hp, hv]
    exact max_le (prev.least m hm fun i j hi hj h => hall i j hi hj (Nat.lt_succ_of_lt h))
      (hall _ _ hr hc (Nat.lt_succ_self _))

theorem read_at {α : Type} [Inhabited α] {n : Usize} (a : Aeneas.Std.Array α n)
    (i : Usize) (hi : i.val < n.val) :
    a.index_usize i ⦃ x => x = a[i.val]! ⦄ := by
  rw [Std.Array.getElem!_Nat_eq, getElem!_pos _ _ (by scalar_tac)]
  exact Std.Array.index_usize_spec a i (by scalar_tac)

private theorem edit_at {α : Type} [Inhabited α] {n : Usize} (a : Aeneas.Std.Array α n)
    (i : Usize) (hi : i.val < n.val) :
    a.index_mut_usize i ⦃ x back => x = a[i.val]! ∧ back = a.set i ⦄ := by
  step
  rw [Std.Array.getElem!_Nat_eq, getElem!_pos _ _ (by scalar_tac)]
  simp_all

private theorem first_cols (query : Query) (books : Books) (t : Table I32) (p : I32)
    (r : Usize) (b : Bytes 8#usize) (c : Usize) (hr : r.val < 32) (hc : c.val ≤ 256)
    (hq : BlockMatches query r.val b 8) (h : Built query books (r.val * 256 + c.val) t p) :
    prepare_lut_loop0_loop0 books t p r b c ⦃ out peak =>
      Built query books ((r.val + 1) * 256) out peak ⦄ := by
  rw [prepare_lut_loop0_loop0]
  simp only [CODEWORDS]
  split
  · have hcol : c.val < 256 := by scalar_tac
    step with read_at as ⟨book, hbook⟩
    step with read_at as ⟨word, hw⟩
    step with sub_dot_spec as ⟨v, hv, hb⟩
    have he : v.val = exactEntry query books r.val c.val := by
      rw [hv, hw, hbook]
      apply Finset.sum_congr rfl
      intro j hj
      rw [hq j (Finset.mem_range.mp hj)]
    step with edit_at
    step
    step with abs_spec
    simp only [lift]
    step*
    rw [index_mut_back_post, a3_post, a2_post, col1_post, ← Nat.add_assoc]
    apply advance hr hcol h v _ he hb
    rw [← i_post]
    simp [core.cmp.impls.OrdI32.max, max_def]
    split <;> scalar_tac
  · have he : r.val * 256 + c.val = (r.val + 1) * 256 := by scalar_tac
    rw [he] at h
    exact WP.spec_ok_pair _ _ _ |>.mpr h
termination_by 256 - c.val
decreasing_by scalar_tac

private theorem first_rows (q : Query) (books : Books) (t : Table I32) (p : I32)
    (r : Usize) (hr : r.val ≤ 32) (h : Built q books (r.val * 256) t p) :
    prepare_lut_loop0 q books t p r ⦃ out peak => Built q books 8192 out peak ⦄ := by
  rw [prepare_lut_loop0]
  simp only [SUBVECTORS]
  split
  · step with block_spec as ⟨block, hblock⟩
    step with first_cols as ⟨t', p', h'⟩
    step as ⟨next, hn⟩
    exact first_rows q books t' p' next (by scalar_tac) (hn.symm ▸ h')
  · have he : r.val = 32 := by scalar_tac
    rw [he] at h
    exact WP.spec_ok_pair _ _ _ |>.mpr h
termination_by 32 - r.val
decreasing_by scalar_tac

def Rounded (t : Table I32) (k : I32) (i j : Nat) (x : I8) : Prop :=
  x.val = ((t[i]!)[j]!.val + k.val / 2) / k.val

def Encoded (t : Table I32) (k : I32) (n : Nat) (lut : Table I8) :=
  Through n fun i j => Rounded t k i j (lut[i]!)[j]!

def Fits (t : Table I32) (k : I32) := Through 8192 fun i j =>
  |(t[i]!)[j]!.val| ≤ 131072 ∧ |(t[i]!)[j]!.val| ≤ 127 * k.val

private theorem last_cols (lut : Table I8) (t : Table I32) (r : Usize) (k : I32) (c : Usize)
    (hr : r.val < 32) (hc : c.val ≤ 256) (hk : LutStep k.val)
    (hf : Fits t k) (h : Encoded t k (r.val * 256 + c.val) lut) :
    prepare_lut_loop1_loop0 lut t r k c ⦃ out => Encoded t k ((r.val + 1) * 256) out ⦄ := by
  rw [prepare_lut_loop1_loop0]
  simp only [CODEWORDS]
  split
  · have hcol : c.val < 256 := by scalar_tac
    step with read_at as ⟨a, ha⟩
    step with read_at as ⟨v, hv⟩
    have hb := hf _ _ hr hcol (by omega)
    dsimp only at hb
    rw [← ha, ← hv] at hb
    obtain ⟨hb1, hb2⟩ := hb
    step with entry_spec as ⟨x, hx⟩
    step with edit_at
    step*
    rw [index_mut_back_post, a2_post, a1_post, col1_post, ← Nat.add_assoc]
    apply write_cell lut r c x hr hcol (Rounded t k) h
    simpa only [Rounded, hv, ha] using hx
  · have he : r.val * 256 + c.val = (r.val + 1) * 256 := by scalar_tac
    rw [he] at h
    exact WP.spec_ok _ |>.mpr h
termination_by 256 - c.val
decreasing_by scalar_tac

private theorem last_rows (lut : Table I8) (t : Table I32) (r : Usize) (k : I32)
    (hr : r.val ≤ 32) (hk : LutStep k.val) (hf : Fits t k)
    (h : Encoded t k (r.val * 256) lut) :
    prepare_lut_loop1 lut t r k ⦃ out => Encoded t k 8192 out ⦄ := by
  rw [prepare_lut_loop1]
  simp only [SUBVECTORS]
  split
  · step with last_cols as ⟨lut', h'⟩
    step as ⟨next, hn⟩
    exact last_rows lut' t next k (by scalar_tac) hk hf (hn.symm ▸ h')
  · have he : r.val = 32 := by scalar_tac
    rw [he] at h
    exact WP.spec_ok _ |>.mpr h
termination_by 32 - r.val
decreasing_by scalar_tac

-- A half-open interval specifies nearest rounding independently of the
-- implementation's division formula. At an exact tie the larger code wins.
theorem nearest (v k x : Int) (hk : 0 < k) (hx : x = (v + k / 2) / k) :
    -k ≤ 2 * (v - k * x) ∧ 2 * (v - k * x) < k := by
  have lo := Int.ediv_mul_le (v + k / 2) (ne_of_gt hk)
  have hi := Int.lt_ediv_mul (v + k / 2) hk
  rw [mul_comm k x, hx]
  omega

def Covers (q : Query) (books : Books) (k : Int) : Prop :=
  Through 8192 fun i j => |exactEntry q books i j| ≤ 127 * k

structure ValidLut (q : Query) (books : Books) (k : I32) (lut : Table I8) (t : Table I32) : Prop where
  scale : LutStep k.val
  rounded : Encoded t k 8192 lut
  covers : Covers q books k.val
  minimal : ∀ m : Int, 0 < m → Covers q books m → k.val ≤ m
  scratch : Through 8192 fun i j => (t[i]!)[j]!.val = exactEntry q books i j
  entries : Through 8192 fun i j =>
    let e := exactEntry q books i j - k.val * (lut[i]!)[j]!.val
    |(lut[i]!)[j]!.val| ≤ 127 ∧ -k.val ≤ 2 * e ∧ 2 * e < k.val

theorem prepare_lut_spec (q : Query) (books : Books) (lut : Table I8) (t : Table I32) :
    prepare_lut q books lut t ⦃ k out scratch => ValidLut q books k out scratch ⦄ := by
  have empty : Built q books 0 t 0#i32 := by
    constructor <;> simp [Through]
  unfold prepare_lut
  step with first_rows as ⟨scratch, peak, built⟩
  obtain ⟨hp, hm⟩ := built.range
  step with lut_step_spec as ⟨k, hk, hk', hc, hmin⟩
  have fit : Fits scratch k := by
    intro i j hi hj hn
    rw [built.cells i j hi hj hn]
    have := built.upper i j hi hj hn
    omega
  have limits : LutStep k.val := ⟨hk, hk'⟩
  step with last_rows as ⟨out, encoded⟩
  all_goals try simp [Encoded, Through]
  refine ⟨limits, encoded, ?_, ?_, built.cells, ?_⟩
  · exact fun i j hi hj hn => (built.upper i j hi hj hn).trans hc
  · intro m hm' cover
    have := built.least (127 * m) (by omega) cover
    omega
  · intro i j hi hj hn
    rw [← built.cells i j hi hj hn]
    have hround := encoded i j hi hj hn
    have ⟨hb, ht⟩ := fit i j hi hj hn
    exact ⟨by rw [abs_le, show (out[i]!)[j]!.val = _ from hround]
              exact (lut_entry_bounds _ _ hb limits ht).2,
      nearest _ _ _ hk hround⟩

-- One codeword per row, with no assumptions about which codes were selected.
theorem ValidLut.score_error {q : Query} {books : Books} {k : I32} {lut : Table I8} {t : Table I32}
    (h : ValidLut q books k lut t) (code : Nat → Fin 256) :
    |(∑ i ∈ Finset.range 32, exactEntry q books i (code i).val) -
      k.val * (∑ i ∈ Finset.range 32, (lut[i]!)[(code i).val]!.val)| ≤ 16 * k.val := by
  let e (i : Nat) := exactEntry q books i (code i).val - k.val * (lut[i]!)[(code i).val]!.val
  have bound (i : Nat) (hi : i ∈ Finset.range 32) : |2 * e i| ≤ k.val := by
    have hr := Finset.mem_range.mp hi
    have hc := (code i).isLt
    have he := (h.entries i _ hr hc (by omega)).2
    exact abs_le.mpr ⟨he.1, he.2.le⟩
  have total := (Finset.abs_sum_le_sum_abs (fun i => 2 * e i) (Finset.range 32)).trans
    (Finset.sum_le_sum bound)
  rw [← Finset.mul_sum, abs_mul] at total
  simp only [Finset.sum_const, Finset.card_range, nsmul_eq_mul, Nat.cast_ofNat] at total
  rw [Finset.mul_sum, ← Finset.sum_sub_distrib]
  change |∑ i ∈ Finset.range 32, e i| ≤ _
  norm_num at total
  omega

#print axioms prepare_lut_spec
#print axioms ValidLut.score_error

end Omnipotent
