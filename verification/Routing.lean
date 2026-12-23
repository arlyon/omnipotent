import Mount
import Storage
open Aeneas Aeneas.Std Result omnipotent_index omnipotent_format.bundle
namespace Omnipotent.Routing

abbrev Sums := Aeneas.Std.Array I32 256#usize

def coord (cs : List Query) (k : Nat) : Int := (cs.map fun v => v.val[k]!.val).sum

def Totals (cs : List Query) (a : Sums) := ∀ k : Nat, k < 256 → a[k]!.val = coord cs k

private theorem coord_bound (cs : List Query) (k : Nat) :
    -128 * (cs.length : Int) ≤ coord cs k ∧ coord cs k ≤ 128 * (cs.length : Int) := by
  induction cs with
  | nil => simp [coord]
  | cons c cs ih =>
    have bound : -128 ≤ c.val[k]!.val ∧ c.val[k]!.val ≤ 127 := by scalar_tac
    simp only [coord, List.map_cons, List.sum_cons, List.length_cons, Nat.cast_add, Nat.cast_one] at *
    omega

private theorem add_center (cs : List Query) (a : Sums) (c : Query) (i : Usize)
    (n : cs.length < 8) (hi : i.val ≤ 256)
    (prev : ∀ k : Nat, k < 256 → a[k]!.val = coord cs k + (if k < i.val then c.val[k]!.val else 0)) :
    coarse_root_loop0_loop0 a c i ⦃ out => Totals (cs ++ [c]) out ⦄ := by
  rw [coarse_root_loop0_loop0]
  split
  · have lt : i.val < 256 := by scalar_tac
    have before := prev _ lt
    simp only [lt_self_iff_false, ↓reduceIte, add_zero] at before
    have bound := coord_bound cs i.val
    step with read_at as ⟨x,hx⟩
    simp only [lift]
    step with read_at as ⟨y,hy⟩
    have by' : -1024 ≤ y.val ∧ y.val ≤ 1024 := by rw [hy, before]; omega
    step as ⟨z,hz⟩
    step as ⟨a',ha⟩
    step as ⟨i',hi'⟩
    refine add_center cs a' c i' n (by scalar_tac) ?_
    intro k hk
    rw [ha, hi']
    by_cases h : i.val = k
    · subst k
      rw [Std.Array.getElem!_Nat_set_eq _ _ _ _ (by scalar_tac), hz, hy, before, hx]
      simp [core.convert.num.FromI32I8.from_val_eq, Std.Array.getElem!_Nat_eq]
    · rw [Std.Array.getElem!_Nat_set_ne _ _ _ _ h, prev k hk]
      split_ifs <;> omega
  · have eq : i.val = 256 := by scalar_tac
    rw [WP.spec_ok]
    intro k hk
    rw [prev k hk, eq, ite_eq_left hk]
    simp [coord]
termination_by 256 - i.val
decreasing_by scalar_tac

private theorem accumulate (cs : Slice Query) (a : Sums) (j : Usize)
    (n : cs.length ≤ 8) (hj : j.val ≤ cs.length) (prev : Totals (cs.val.take j.val) a) :
    coarse_root_loop0 cs a j ⦃ out => Totals cs.val out ⦄ := by
  rw [coarse_root_loop0]
  split
  · have lt : j.val < cs.val.length := by scalar_tac
    step as ⟨c,hc⟩
    step with add_center (cs.val.take j.val) a c 0#usize
      (by rw [List.length_take]; scalar_tac) (by simp) (by simpa [Totals] using prev) as ⟨out,hout⟩
    step as ⟨j',hj'⟩
    refine accumulate cs out j' n (by scalar_tac) ?_
    rw [hj', List.take_succ_eq_append_getElem lt, ← hc]
    exact hout
  · have eq : j.val = cs.val.length := by scalar_tac
    simpa [eq] using prev
termination_by cs.length - j.val
decreasing_by scalar_tac

def peak (cs : List Query) (n : Nat) := max 1 ((Finset.range n).sup fun k => (coord cs k).natAbs)

private theorem max_loop (cs : List Query) (a : Sums) (p : I32) (i : Usize)
    (n : cs.length ≤ 8) (sums : Totals cs a) (hi : i.val ≤ 256) (hp : p.val = peak cs i.val) :
    coarse_root_loop1 a p i ⦃ out => out.val = peak cs 256 ⦄ := by
  rw [coarse_root_loop1]
  split
  · have lt : i.val < 256 := by scalar_tac
    step with read_at as ⟨x,hx⟩
    have bound := coord_bound cs i.val
    have eq : x.val = coord cs i.val := by rw [hx, sums _ lt]
    have okAbs : -2147483648 ≤ |x.val| ∧ |x.val| < 2147483648 :=
      ⟨(by have := abs_nonneg x.val; omega), abs_lt.mpr (by omega)⟩
    unfold core.num.I32.abs
    step with mk_spec |x.val| okAbs as ⟨y,hy⟩
    simp only [lift]
    step as ⟨i',hi'⟩
    refine max_loop cs a _ i' n sums (by scalar_tac) ?_
    rw [core.cmp.impls.OrdI32.max_val, hp, hy, eq, hi']
    simp [peak, Finset.range_add_one, Finset.sup_insert, max_left_comm, max_comm]
  · have eq : i.val = 256 := by scalar_tac
    simpa [eq] using hp
termination_by 256 - i.val
decreasing_by scalar_tac

def component (cs : List Query) (i : Nat) := (coord cs i * 127).tdiv (peak cs 256)

def Matches (cs : List Query) (root : Query) (n : Nat) :=
  ∀ i : Nat, i < n → root.val[i]!.val = component cs i

private theorem scale_loop (cs : List Query) (a : Sums) (p : I32) (i : Usize) (root : Query)
    (n : cs.length ≤ 8) (sums : Totals cs a) (hp : p.val = peak cs 256)
    (hi : i.val ≤ 256) (prev : Matches cs root i.val) :
    coarse_root_loop2 a p i root ⦃ out => Matches cs out 256 ⦄ := by
  rw [coarse_root_loop2]
  split
  · have lt : i.val < 256 := by scalar_tac
    have bound := coord_bound cs i.val
    have pos : 0 < p.val := by rw [hp]; unfold peak; omega
    step with read_at as ⟨x,hx⟩
    have eq : x.val = coord cs i.val := by rw [hx, sums _ lt]
    step as ⟨prod,mul⟩
    step as ⟨scaled,div⟩
    have formula : scaled.val = component cs i.val := by rw [div,mul,eq,hp]; rfl
    have small : scaled.val.natAbs ≤ 127 := by
      rw [formula, component, Int.natAbs_tdiv, Int.natAbs_mul, Int.natAbs_natCast]
      apply Nat.div_le_of_le_mul
      exact Nat.mul_le_mul_right 127 (le_max_of_le_right (Finset.le_sup
        (f := fun k => (coord cs k).natAbs) (Finset.mem_range.mpr lt)))
    have cast := IScalar.val_mod_pow_inBounds .I8 scaled (by norm_num; omega) (by norm_num; omega)
    simp only [lift]
    step as ⟨out,ho⟩
    step as ⟨j,hj⟩
    refine scale_loop cs a p j out n sums hp (by scalar_tac) ?_
    intro k hk
    rw [ho, ← Std.Array.getElem!_Nat_eq]
    by_cases h : i.val = k
    · rw [Std.Array.getElem!_Nat_set_eq _ _ _ _ (by scalar_tac), cast, formula, h]
    · rw [Std.Array.getElem!_Nat_set_ne _ _ _ _ h, Std.Array.getElem!_Nat_eq]
      exact prev k (by scalar_tac)
  · have eq : i.val = 256 := by scalar_tac
    simpa [eq] using prev
termination_by 256 - i.val
decreasing_by scalar_tac

private theorem initial (n : Usize) (k : Nat) (hk : k < n.val) :
    ((Std.Array.repeat n 0#i32)[k]!).val = 0 := by
  rw [Std.Array.getElem!_Nat_eq, Std.Array.repeat_val, getElem!_pos _ _ (by simpa using hk),
    List.getElem_replicate]
  rfl

-- Definitional equality unfolds the extracted 256-element repeat.
set_option maxRecDepth 4096 in
theorem coarse_spec (centers : Slice Query) (n : centers.length ≤ 8) :
    coarse_root centers ⦃ out => Matches centers.val out 256 ⦄ := by
  unfold coarse_root
  let zero := Std.Array.repeat 256#usize 0#i32
  have hz : Totals (centers.val.take (0#usize).val) zero := by
    intro k hk
    exact (initial 256#usize k hk).trans (by simp [coord])
  step with accumulate centers zero 0#usize n (by simp) hz as ⟨a,sums⟩
  step with max_loop centers.val a 1#i32 0#usize n sums (by simp) (by simp [peak]) as ⟨p,hp⟩
  exact scale_loop centers.val a p 0#usize _ n sums hp (by simp) (by intro k hk; simp at hk)

theorem group_spec (clusters id : Usize) (hc : clusters.val ≤ 256)
    (hi : id.val < (clusters.val + 7) / 8) :
    root_group clusters id ⦃ first count => first.val = id.val * 8 ∧
      count.val = min 8 (clusters.val - first.val) ∧ 1 ≤ count.val ∧ first.val + count.val ≤ clusters.val ⦄ := by
  simp only [root_group, FAN, lift]
  step*
  simp [core.cmp.impls.OrdUsize.min]
  split <;> scalar_tac

theorem rank_spec (slot : U16) (id : U32) (proj : I32) (norm : U32) (leaf : Bool) :
    search.routing_rank slot id proj norm leaf ⦃ r => r.slot = slot ∧ r.id = id ∧
      r.negative.val = -(proj.val * norm.val) ∧ r.projection = if leaf then proj else 0#i32 ⦄ := by
  obtain ⟨score, eq, bound⟩ := WP.spec_exists (normalized_score_spec proj norm)
  have hi : score.val ≤ 9223372036854775807 := by scalar_tac
  simp only [search.routing_rank, lift, I64.Insts.CoreConvertFromU32.from]
  step*

-- Relate the mounted coarse vector, its stored inverse norm, and the scalar
-- kernel's signed routing rank to the catalog's independent root definition.
theorem root_score (q : Query) (group : List Catalog.Cluster) (cs : Slice Query)
    (matchCenters : cs.val = group.map Catalog.Cluster.center) (n : group.length ≤ 8)
    (slot : U16) (id : U32) :
    coarse_root cs ⦃ v => inverse_norm v ⦃ norm => dot q v ⦃ proj =>
      search.routing_rank slot id proj norm false ⦃ rank =>
        rankKey rank = Catalog.key (Catalog.rootScore q group) slot.val id.val ⦄ ⦄ ⦄ ⦄ := by
  refine WP.spec_mono (coarse_spec cs (by simpa [Slice.length, matchCenters] using n)) ?_
  intro v hv
  refine WP.spec_mono (inverse_norm_spec v) ?_
  intro norm hn
  refine WP.spec_mono (dot_spec q v) ?_
  rintro proj ⟨hp,_,_⟩
  refine WP.spec_mono (rank_spec slot id proj norm false) ?_
  rintro r ⟨hs,hi,hr,hz⟩
  have projEq : dotPrefix q v 256 = ∑ i ∈ Finset.range 256, q.val[i]!.val * component cs.val i := by
    apply Finset.sum_congr rfl; intro i h; rw [hv _ (Finset.mem_range.mp h)]
  have sq : dotPrefix v v 256 = ((∑ i ∈ Finset.range 256, (component cs.val i).natAbs ^ 2 : Nat) : Int) := by
    rw [Nat.cast_sum]
    apply Finset.sum_congr rfl
    intro i h
    rw [hv _ (Finset.mem_range.mp h), Nat.cast_pow, Int.natAbs_sq, sq]
  simp only [rankKey, hs, hi, hr, hz, hp, hn, projEq, sq, Int.toNat_natCast, matchCenters,
    component, peak, coord, List.map_map, Function.comp_def, Catalog.key, Catalog.rootScore]
  rfl

-- Ranking uses projection as its last field. It is payload for an IVF leaf,
-- not a tie breaker between different logical cluster identities.
def routeKey (r : Rank) : RankKey := Catalog.key (-r.negative.val) r.slot.val r.id.val

theorem distinct_order (x y : Rank) (different : x.slot.val ≠ y.slot.val ∨ x.id.val ≠ y.id.val) :
    Rank.Insts.CoreCmpOrd.cmp x y ⦃ o => o = .lt ↔ routeKey x < routeKey y ⦄ := by
  refine WP.spec_mono (rank_cmp_spec x y) ?_
  intro o ho
  rw [ho, compare_lt_iff_lt]
  simp only [rankKey, routeKey, Catalog.key, Prod.Lex.lt_iff, ofLex_toLex, neg_neg]
  omega

-- The mounted adapter exposes counts and individual records, never a list
-- of selected roots. A slot's record extent comes from its actual cache plan.
variable {S B : Type} {src : search.RootSource S} {buf : search.RootBuffer B}

structure RootAccess (src : search.RootSource S) (s : S) (lib : Catalog.Library) (q : Query) : Prop where
  count : ∀ (slot : Usize) entry, lib[slot.val]? = some entry → src.count s slot ⦃ n =>
    match entry with
    | none => n.val = 0
    | some b => ∃ (stride c dir overhead cached : Usize) (extent : U64),
        c.val = b.clusters.length ∧ dir.val ≤ 2096 ∧ dir.val ≤ extent.val ∧ stride.val < 2^32 ∧
        cache_plan stride c dir extent = ok (some (overhead,cached)) ∧ n.val = (overhead.val - 8) / 260 ⦄
  project : ∀ (slot id : Usize) b, lib[slot.val]? = some (some b) →
    id.val < (b.clusters.length+7)/8 → src.project s slot id ⦃ proj norm =>
      ∃ (c first n : Usize) (cs : Slice Query) (v : Query), c.val = b.clusters.length ∧
        root_group c id = ok (first,n) ∧
        cs.val = ((b.clusters.drop first.val).take n.val).map Catalog.Cluster.center ∧
        coarse_root cs = ok v ∧ inverse_norm v = ok norm ∧ dot q v = ok proj ⦄

-- Standard vector operations, independent of the query, slots, and budget.
-- The location sort is allowed to return *any* permutation.
structure Buffer (buf : search.RootBuffer B) where
  keys : B → List RankKey
  reset : ∀ w, buf.reset w ⦃ out => keys out = [] ⦄
  append : ∀ w r, (keys w).length < 1024 → buf.append w r ⦃ out => keys out = keys w ++ [rankKey r] ⦄
  sort : ∀ w, buf.sort_by_rank w ⦃ out => (keys out).Perm (keys w) ∧ (keys out).Pairwise (· ≤ ·) ⦄
  shorten : ∀ w k, buf.shorten w k ⦃ out => keys out = (keys w).take k.val ⦄
  reorder : ∀ w, buf.sort_by_location w ⦃ out => (keys out).Perm (keys w) ⦄

variable {s : S} {lib : Catalog.Library} {q : Query}

private theorem project_key (access : RootAccess src s lib q) (slot id : Usize) (b : Catalog.Bundle)
    (present : lib[slot.val]? = some (some b)) (small : b.clusters.length ≤ 256)
    (hs : slot.val < 32) (hi : id.val < (b.clusters.length+7)/8) :
    src.project s slot id ⦃ proj norm =>
      search.routing_rank (UScalar.cast .U16 slot) (UScalar.cast .U32 id) proj norm false ⦃ r =>
        rankKey r = Catalog.key (Catalog.rootScore q ((b.clusters.drop (8*id.val)).take 8)) slot.val id.val ⦄ ⦄ := by
  refine WP.spec_mono (access.project slot id b present hi) ?_
  rintro ⟨proj,norm⟩ ⟨c,first,n,cs,v,hc,run,centers,coarse,inverse,projection⟩
  have group := group_spec c id (by omega) (by omega)
  rw [run,WP.spec_ok] at group
  obtain ⟨start,size,_,_⟩ := group
  have chunk : cs.val = ((b.clusters.drop (8*id.val)).take 8).map Catalog.Cluster.center := by
    rw [centers,size,hc,start,Nat.mul_comm id.val,← List.length_drop]
    rw [← List.take_take,List.take_length]
  have spec := root_score q _ cs chunk (by simp) (UScalar.cast .U16 slot) (UScalar.cast .U32 id)
  rw [coarse,WP.spec_ok,inverse,WP.spec_ok,projection,WP.spec_ok,
    UScalar.cast_val_mod_pow_of_inBounds_eq .U16 slot (by norm_num; omega),
    UScalar.cast_val_mod_pow_of_inBounds_eq .U32 id (by norm_num; omega)] at spec
  exact spec

private theorem records (access : RootAccess src s lib q) (buffer : Buffer buf) (w : B)
    (slot n id : Usize) (entry : Option Catalog.Bundle) (present : lib[slot.val]? = some entry)
    (small : ∀ b, entry = some b → b.clusters.length ≤ 256) (hs : slot.val < 32)
    (count : n.val = (Catalog.slotRoots (entry,slot.val)).length)
    (room : (buffer.keys w).length ≤ slot.val * 32 + id.val) :
    search.select_roots_loop0_loop0 src buf s w slot n id ⦃ out =>
      buffer.keys out = buffer.keys w ++
        (((Catalog.slotRoots (entry,slot.val)).drop id.val).map (Catalog.rootKey q)) ⦄ := by
  rw [search.select_roots_loop0_loop0]
  split
  · have lt : id.val < n.val := by scalar_tac
    cases entry with
    | none => simp [Catalog.slotRoots] at count; omega
    | some b =>
      have bound := small b rfl
      have size : n.val = (b.clusters.length+7)/8 := by simpa [Catalog.slotRoots] using count
      refine WP.spec_bind (project_key access slot id b present bound hs (by omega)) ?_
      rintro ⟨proj,norm⟩ rank
      simp only [lift,bind_ok]
      refine WP.spec_bind rank ?_
      intro r hr
      refine WP.spec_bind (buffer.append w r (by omega)) ?_
      intro next pushed
      step as ⟨j,hj⟩
      refine WP.spec_mono (records access buffer next slot n j _ present small hs count
        (by rw [pushed,List.length_append]; simp; omega)) ?_
      intro out hout
      rw [hout,pushed,hr,hj,List.drop_eq_getElem_cons (show id.val < (Catalog.slotRoots (some b,slot.val)).length by omega)]
      simp only [Catalog.slotRoots,List.getElem_map,List.getElem_range,List.map_cons,Catalog.rootKey,
        List.append_assoc,List.singleton_append]
  · have ge : n.val ≤ id.val := by scalar_tac
    rw [List.drop_eq_nil_of_le (count ▸ ge : (Catalog.slotRoots (entry,slot.val)).length ≤ id.val)]
    simp
termination_by n.val - id.val
decreasing_by scalar_tac

private theorem slots_loop (access : RootAccess src s lib q) (buffer : Buffer buf) (w : B)
    (slots slot : Usize) (size : slots.val = lib.length) (limit : lib.length ≤ 32)
    (small : ∀ (i : Nat) (b : Catalog.Bundle), lib[i]? = some (some b) → b.clusters.length ≤ 256)
    (le : slot.val ≤ slots.val) (room : (buffer.keys w).length ≤ slot.val * 32) :
    search.select_roots_loop0 src buf s slots w slot ⦃ out =>
      buffer.keys out = buffer.keys w ++
        (((lib.zipIdx.drop slot.val).flatMap Catalog.slotRoots).map (Catalog.rootKey q)) ⦄ := by
  rw [search.select_roots_loop0]
  split
  · have lt : slot.val < lib.length := by scalar_tac
    have present := List.getElem?_eq_getElem lt
    have bound : ∀ b, lib[slot.val] = some b → b.clusters.length ≤ 256 := by
      intro b hb; exact small _ _ (present.trans (by rw [hb]))
    refine WP.spec_bind (access.count slot _ present) ?_
    intro n hn
    have count : n.val = (Catalog.slotRoots (lib[slot.val],slot.val)).length ∧ n.val ≤ 32 := by
      cases he : lib[slot.val] with
      | none => simp [he,Catalog.slotRoots] at hn ⊢; omega
      | some b =>
        rw [he] at hn
        obtain ⟨stride,c,dir,overhead,cached,extent,hc,hd,hext,hs,run,len⟩ := hn
        have nb := bound b he
        have spec := Mount.cache_spec stride c dir extent (by omega) hd hext hs
        rw [run,WP.spec_ok] at spec
        have overheadEq := spec.1
        simp [Catalog.slotRoots]; omega
    refine WP.spec_bind (records access buffer w slot n 0#usize _ present bound (by omega)
      count.1 (by simpa using room)) ?_
    intro next pushed
    step as ⟨j,hj⟩
    refine WP.spec_mono (slots_loop access buffer next slots j size limit small (by omega)
      (by rw [pushed,List.length_append,List.length_map,List.length_drop]; omega)) ?_
    intro out hout
    rw [hout,pushed,hj,List.drop_eq_getElem_cons (show slot.val < lib.zipIdx.length by simpa),
      List.getElem_zipIdx,List.flatMap_cons,List.map_append,List.append_assoc]
    simp
  · have ge : slots.val ≤ slot.val := by scalar_tac
    rw [List.drop_eq_nil_of_le (show lib.zipIdx.length ≤ slot.val by simp; omega)]
    simp
termination_by slots.val - slot.val
decreasing_by scalar_tac

theorem select_roots (access : RootAccess src s lib q) (buffer : Buffer buf) (w : B)
    (slots k : Usize) (p : Catalog.Limits) (size : slots.val = lib.length) (limit : lib.length ≤ 32)
    (budget : k.val = p.roots)
    (small : ∀ (i : Nat) (b : Catalog.Bundle), lib[i]? = some (some b) → b.clusters.length ≤ 256) :
    search.select_roots src buf s slots k w ⦃ out =>
      (buffer.keys out).Perm ((Catalog.chosenRoots lib q p).map (Catalog.rootKey q)) ⦄ := by
  unfold search.select_roots
  refine WP.spec_bind (buffer.reset w) ?_
  intro initial empty
  refine WP.spec_bind (slots_loop access buffer initial slots 0#usize size limit small (by simp) (by simp [empty])) ?_
  intro all hall
  simp only [empty,List.nil_append,show (0#usize).val = 0 by rfl,List.drop_zero] at hall
  refine WP.spec_bind (buffer.sort all) ?_
  rintro sorted ⟨perm,ordered⟩
  have same := List.Perm.eq_of_pairwise (fun _ _ _ _ => le_antisymm) ordered
    (List.pairwise_insertionSort (· ≤ ·) (buffer.keys all))
    (perm.trans (List.perm_insertionSort _ _).symm)
  refine WP.spec_bind (buffer.shorten sorted k) ?_
  intro kept hkept
  refine WP.spec_mono (buffer.reorder kept) ?_
  intro out h
  rw [hkept,same,hall,budget] at h
  rw [Catalog.chosenRoots,Catalog.select_keys]
  exact h

private theorem in_selection {α : Type} (k : Nat) (rank : α → RankKey) (xs : List α)
    (x : α) (hx : x ∈ Catalog.select k rank xs) : x ∈ xs :=
  (List.mem_insertionSort _).mp (List.mem_of_mem_take hx)

theorem root_provenance (lib : Catalog.Library) (q : Query) (p : Catalog.Limits)
    (r : Catalog.Root) (hr : r ∈ Catalog.chosenRoots lib q p) :
    lib[r.slot]? = some (some r.bundle) ∧ r.group = (r.bundle.clusters.drop (8*r.id)).take 8 := by
  obtain ⟨⟨entry,slot⟩,he,hroot⟩ := List.mem_flatMap.mp (in_selection _ _ _ r hr)
  obtain ⟨_,hslot,selected⟩ := List.mem_zipIdx he
  unfold Catalog.slotRoots at hroot
  cases entry with
  | none => simp at hroot
  | some b =>
    obtain ⟨i,_,rfl⟩ := List.mem_map.mp hroot
    simp only [Nat.sub_zero,Nat.zero_add] at selected hslot
    exact ⟨List.getElem?_eq_some_iff.mpr ⟨hslot,selected.symm⟩,rfl⟩

theorem provenance (lib : Catalog.Library) (q : Query) (p : Catalog.Limits)
    (l : Catalog.Leaf) (hl : l ∈ Catalog.route lib q p) :
    lib[l.slot]? = some (some l.bundle) ∧ l.bundle.clusters[l.id]? = some l.cluster ∧
    0 < l.cluster.rows.length := by
  obtain ⟨r,hr,child⟩ := List.mem_flatMap.mp (in_selection _ _ _ l hl)
  obtain ⟨present,group⟩ := root_provenance lib q p r hr
  obtain ⟨⟨c,j⟩,hj,eq⟩ := List.mem_filterMap.mp child
  obtain ⟨_,bound,hc⟩ := List.mem_zipIdx hj
  simp only [Nat.sub_zero,Nat.zero_add,group] at hc bound
  dsimp only at eq
  split at eq
  · contradiction
  cases Option.some.inj eq
  simp only [List.length_take,List.length_drop,List.getElem_take,List.getElem_drop] at bound hc
  refine ⟨present,List.getElem?_eq_some_iff.mpr ⟨by dsimp; omega,?_⟩,?_⟩
  · simpa [Nat.mul_comm] using hc.symm
  · rename_i nonempty; simpa [List.length_pos_iff] using nonempty

def firstRow (l : Catalog.Leaf) := ((l.bundle.clusters.take l.id).map fun c => c.rows.length).sum

def SpanOf (q : Query) (l : Catalog.Leaf) (s : Span) : Prop :=
  s.slot.val = l.slot ∧ s.leaf.val = l.id ∧ s.first.val = firstRow l ∧
    s.end.val = firstRow l + l.cluster.rows.length ∧
    s.bias.val = dotPrefix q l.cluster.center 256 * 2^(14-l.bundle.centerBits.val)

-- The decoded pair supplies logical boundaries; the unnormalized projection,
-- not the centroid's norm-weighted routing score, supplies the PQ bias.
theorem span_spec (q : Query) (l : Catalog.Leaf) (slot : U16) (id first stop : U32)
    (hs : slot.val = l.slot) (hi : id.val = l.id) (small : l.id < 256)
    (start : first.val = firstRow l) (finish : stop.val = firstRow l + l.cluster.rows.length) :
    dot q l.cluster.center ⦃ proj => search.routing_rank slot id proj l.cluster.norm true ⦃ r =>
      routeKey r = Catalog.leafKey q l ∧
      ((V2.header l.bundle).bias r.projection ⦃ bias => search.leaf_span r first stop bias ⦃ s =>
        SpanOf q l s ⦄ ⦄) ⦄ ⦄ := by
  refine WP.spec_mono (dot_spec q l.cluster.center) ?_
  rintro proj ⟨hp,_,_⟩
  refine WP.spec_mono (rank_spec slot id proj l.cluster.norm true) ?_
  rintro r ⟨rs,ri,rn,rp⟩
  have bits : (V2.header l.bundle).center_bits.val = l.bundle.centerBits.val := by
    change l.bundle.centerBits.val % 256 = _
    exact Nat.mod_eq_of_lt (by omega)
  constructor
  · simp [routeKey, Catalog.leafKey, rs, ri, rn, hp, hs, hi]
  refine WP.spec_mono (bias_spec _ _ (by rw [bits]; omega)) ?_
  intro bias hb
  have cast := UScalar.cast_val_mod_pow_of_inBounds_eq .U16 r.id (by rw [ri,hi]; norm_num; omega)
  rw [ri] at cast
  simp [search.leaf_span, lift, SpanOf, cast, rs, ri, hb, rp, bits, hp, hs, hi, start, finish]

-- Read two adjacent entries of the directory generated from logical lengths.
private theorem pair (ns : List Nat) (base i n : Nat) (present : ns[i]? = some n) :
    (base :: V2.ends base ns)[i]? = some (base + (ns.take i).sum) ∧
    (base :: V2.ends base ns)[i+1]? = some (base + (ns.take i).sum + n) := by
  induction ns generalizing base i with
  | nil => simp at present
  | cons x ns ih =>
    cases i with
    | zero => simp at present; simp [V2.ends, present]
    | succ i => simpa [V2.ends, Nat.add_assoc] using ih (base+x) i (by simpa using present)

theorem selected_pair (lib : Catalog.Library) (q : Query) (p : Catalog.Limits)
    (l : Catalog.Leaf) (hl : l ∈ Catalog.route lib q p) (valid : V2.Valid l.bundle) :
    let table := 0 :: V2.ends 0 (V2.sizes l.bundle.clusters)
    l.id < 256 ∧ table[l.id]? = some (firstRow l) ∧
      table[l.id+1]? = some (firstRow l + l.cluster.rows.length) := by
  have present := (provenance lib q p l hl).2.1
  have atIndex : (V2.sizes l.bundle.clusters)[l.id]? = some l.cluster.rows.length := by
    simp [V2.sizes, List.getElem?_map, present]
  refine ⟨lt_of_lt_of_le (List.getElem?_eq_some_iff.mp present).choose valid.1, ?_⟩
  simpa [firstRow, V2.sizes, Function.comp_def] using
    pair _ 0 _ _ atIndex

def rowId (r : Storage.Row) := (r.1.val, r.2)
def identityOf (c : Catalog.Candidate) := (c.leaf.slot, c.id)

theorem row_sequence {α : Type} (l : Catalog.Leaf) (slot : U16) (first : Nat) (xs : List α)
    (hs : slot.val = l.slot) :
    (Storage.rows slot first xs.length).map rowId =
      (xs.zipIdx.map fun (_, i) => (l.slot, first+i)) := by
  unfold Storage.rows
  rw [List.range'_eq_map_range, List.map_map]
  have e : xs.zipIdx.map Prod.snd = List.range xs.length := by
    simp [List.range'_eq_map_range]
  rw [← e]
  simp only [List.map_map, Function.comp_def, rowId, hs]

private theorem spans (q : Query) (ls : List Catalog.Leaf) (ss : List Span)
    (pairs : List.Forall₂ (SpanOf q) ls ss) (ne : ∀ l ∈ ls, 0 < l.cluster.rows.length) :
    (∀ s ∈ ss, s.first.val < s.end.val) ∧
    (Storage.selected ss).map rowId = (ls.flatMap Catalog.expand).map identityOf := by
  induction pairs with
  | nil => simp [Storage.selected]
  | @cons l s ls ss h _ ih =>
    obtain ⟨hs, _, start, stop, _⟩ := h
    obtain ⟨pos, rest⟩ := List.forall_mem_cons.mp ne
    obtain ⟨bounds, eq⟩ := ih rest
    refine ⟨List.forall_mem_cons.mpr ⟨by omega, bounds⟩, ?_⟩
    rw [Storage.selected, List.map_append, eq, List.flatMap_cons, List.map_append, start, stop,
      Nat.add_sub_cancel_left, row_sequence l s.slot _ _ hs]
    simp [Catalog.expand, identityOf, firstRow, Function.comp_def]

-- Physical scan order and read windows may differ. At fixed logical limits
-- their successful traces still contain exactly the catalog's requested IDs.
theorem route_coverage (lib : Catalog.Library) (q : Query) (p : Catalog.Limits)
    (requested trimmed physical : List Span) (pairs : List.Forall₂ (SpanOf q) (Catalog.route lib q p) requested)
    (left : U64) (budget : left.val = p.scanBytes / 32) (run : Storage.budget requested left = ok trimmed)
    (order : physical.Perm trimmed) (base : U16 → U64) (jobs : List Storage.Job)
    (scan : Storage.Scan base physical jobs) :
    ((Storage.seen jobs).map rowId).Perm
      ((Catalog.budgeted p.scanBytes ((Catalog.route lib q p).map Catalog.expand)).map identityOf) ∧
    (Storage.seen jobs).length * 32 ≤ p.scanBytes := by
  obtain ⟨valid, ids⟩ := spans q _ _ pairs (fun l hl => (provenance lib q p l hl).2.2)
  obtain ⟨perm, bound⟩ := Storage.coverage valid _ _ budget trimmed run order scan
  have h := perm.map rowId
  rw [List.map_take, ids] at h
  unfold Catalog.budgeted
  rw [List.map_take, ← List.flatMap_def]
  exact ⟨h, bound⟩

#print axioms selected_pair
#print axioms route_coverage
#print axioms span_spec
#print axioms provenance
#print axioms select_roots
#print axioms distinct_order
#print axioms root_score
#print axioms coarse_spec
#print axioms group_spec
#print axioms rank_spec
end Omnipotent.Routing
