import Catalog
open Aeneas Aeneas.Std Result omnipotent_index omnipotent_index.search
namespace Omnipotent.Page
open Shortlist

-- The heap contract has no scoring or filtering operation. A full heap
-- reports its greatest key and accept replaces it unconditionally.
variable {T : Type} {ops : Frontier T}
structure Heap (ops : Frontier T) where
  k : Nat
  rep : T → List RankKey → Prop
  tip : T → Option Rank
  peek : ∀ s xs, rep s xs → ops.worst s = ok ((tip s).map Rank.negative)
  shape : ∀ s xs, rep s xs → match tip s with
    | none => xs.length < k
    | some w => xs.length = k ∧ xs.getLast? = some (rankKey w)
  push : ∀ s xs r, rep s xs → ops.accept s r ⦃ out =>
    rep out (List.orderedInsert (· ≤ ·) (rankKey r) (if xs.length < k then xs else xs.dropLast)) ⦄

def Prior (b : Batch) (i : Nat) (xs : List RankKey) :=
  ∀ x ∈ xs, |(ofLex x).1| ≤ scoreLimit ∧
    ((ofLex (ofLex x).2).1 < b.slot.val ∨
      ((ofLex (ofLex x).2).1 = b.slot.val ∧ (ofLex (ofLex (ofLex x).2).2).1 < b.first.val + i))

private theorem tip_mem (h : Heap ops) {s : T} {xs : List RankKey} (rep : h.rep s xs)
    {w : Rank} (hw : w ∈ h.tip s) : rankKey w ∈ xs := by
  have shape := h.shape _ _ rep
  change h.tip s = some w at hw
  rw [hw] at shape
  exact List.mem_of_getLast? shape.2

private theorem prior_next (b : Batch) (lut : Table I8) (c : Code) (i : Nat)
    (params : ValidParams b.bias.val b.step.val) {xs : List RankKey} (prior : Prior b i xs) :
    Prior b (i+1) (pageKey b lut i c :: xs) := by
  obtain ⟨s, hs, small⟩ := WP.spec_exists (lookup_sum_spec lut c)
  obtain ⟨neg, eq, bound⟩ := WP.spec_exists (negative_score_spec b.bias b.step s params small)
  intro x hx
  rcases List.mem_cons.mp hx with rfl | old
  · rw [eq, hs] at bound
    exact ⟨bound, Or.inr ⟨rfl, by simp [pageKey]⟩⟩
  · obtain ⟨hb, earlier⟩ := prior x old
    exact ⟨hb, by omega⟩

-- The rejected branch leaves both the heap and its cached threshold intact.
private theorem update (h : Heap ops) (b : Batch) (lut : Table I8) (shift : U32) (d : I32)
    (prepared : Prepared b lut shift d) (s : T) (limit : I32) (xs : List RankKey)
    (rep : h.rep s (top h.k xs)) (ready : Ready b lut (h.tip s) limit)
    (item : RankKey) (o : Option Rank) (decision : Decision item (h.tip s) o)
    (bounds : ∀ x ∈ item :: xs, |(ofLex x).1| ≤ scoreLimit) :
    (match o with
    | none => ok (s,limit)
    | some r => do
      let s' ← ops.accept s r
      let n ← ops.worst s'
      let next ← threshold n b.bias shift d
      ok (s',next)) ⦃ next cutoff => h.rep next (top h.k (item :: xs)) ∧
        Ready b lut (h.tip next) cutoff ⦄ := by
  have shape := h.shape _ _ rep
  cases o with
  | none =>
    have same : top h.k (item :: xs) = top h.k xs := by
      rw [← offer_spec, offer]
      cases eq : h.tip s with
      | none => simp [Decision, eq] at decision
      | some w =>
        rw [eq] at shape
        obtain ⟨size, last⟩ := shape
        simp [Decision, eq] at decision
        simp [size, last, not_lt.mpr decision]
    rw [same, WP.spec_ok]
    exact ⟨rep, ready⟩
  | some r =>
    obtain ⟨wins, key, _⟩ := decision
    refine WP.spec_bind (h.push _ _ r rep) ?_
    intro next accepted
    have kept : h.rep next (top h.k (item :: xs)) := by
      rw [← offer_spec, offer]
      rw [key] at accepted
      cases eq : h.tip s with
      | none =>
        rw [eq] at shape
        simp only [ite_eq_left shape] at accepted ⊢
        exact accepted
      | some w =>
        rw [eq] at shape
        obtain ⟨size, last⟩ := shape
        have lt := wins w eq
        simpa [size, last, lt] using accepted
    rw [h.peek _ _ kept]
    have bounded : ∀ w ∈ h.tip next, |w.negative.val| ≤ scoreLimit := by
      intro w hw
      exact bounds _ ((provenance _ _).subset (tip_mem h kept hw))
    simp
    refine WP.spec_bind (prepared _ bounded) ?_
    intro cutoff fresh
    exact (WP.spec_ok _).mpr ⟨kept, fresh⟩

def keys (b : Batch) (lut : Table I8) (start : Nat) (codes : List Code) : List RankKey :=
  (codes.zipIdx start).map fun (c,i) => pageKey b lut i c

private theorem loop (h : Heap ops) (b : Batch) (lut : Table I8)
    {L : Type} (impl : Lookup L) (lookup : L)
    (same : ∀ c, impl.sum lookup lut c = lookup_sum lut c) (shift : U32) (d : I32)
    (params : ValidParams b.bias.val b.step.val) (prepared : Prepared b lut shift d)
    (len i : Usize) (codes : Slice Code) (s : T) (limit : I32) (xs : List RankKey)
    (rep : h.rep s (top h.k xs)) (ready : Ready b lut (h.tip s) limit)
    (prior : Prior b i.val xs) (le : i.val + codes.length = len.val)
    (fit : b.first.val + len.val ≤ 2^32) :
    scan_with_loop ops impl s b.slot b.first b.bias b.step lut codes lookup shift d limit i ⦃ out =>
      h.rep out (top h.k (xs ++ keys b lut i.val codes.val)) ⦄ := by
  rw [scan_with_loop]
  step as ⟨empty, he⟩
  split
  · have nil : codes.val = [] := by simp_all [Slice.length]
    simpa [nil, keys] using rep
  · have pos : 0 < codes.length := by scalar_tac
    step as ⟨c, hc⟩
    have later : ∀ w ∈ h.tip s, Later b i w := by
      intro w hw
      exact (prior _ ((provenance _ _).subset (tip_mem h rep hw))).2
    rw [same c]
    refine WP.spec_bind (ready c i (by scalar_tac) later) ?_
    intro sum trial
    refine WP.spec_bind trial ?_
    intro result decision
    have nextPrior := prior_next b lut c i.val params prior
    refine WP.spec_bind (update h b lut shift d prepared s limit xs rep ready _ result decision
      (fun x hx => (nextPrior x hx).1)) ?_
    rintro ⟨next, cutoff⟩ ⟨kept, fresh⟩
    step as ⟨j, off⟩
    step as ⟨tail, ht, size⟩
    have eq : codes.val = c :: tail.val := by
      rw [ht, hc]
      exact List.drop_eq_getElem_cons (i := 0) (l := codes.val) pos
    refine WP.spec_mono (loop h b lut impl lookup same shift d params prepared len j tail next cutoff
      (pageKey b lut i.val c :: xs) kept fresh (by rw [off]; exact nextPrior)
      (by rw [off, size]; change i.val + 1 + (codes.length - 1) = len.val; omega) fit) ?_
    intro out post
    rw [off] at post
    rw [eq, keys, List.zipIdx_cons, List.map_cons, permuted _ List.perm_middle]
    exact post
termination_by codes.length
decreasing_by
  have one : (1#usize).val = 1 := by simp
  omega

-- xs are all previously scored ranks, not just the surviving heap entries.
theorem scan_with_spec (h : Heap ops) (s : T) (xs : List RankKey) (b : Batch)
    (lut : Table I8) (codes : Slice Code) {L : Type} (impl : Lookup L) (lookup : L)
    (same : ∀ c, impl.sum lookup lut c = lookup_sum lut c)
    (params : ValidParams b.bias.val b.step.val) (rep : h.rep s (top h.k xs))
    (prior : Prior b 0 xs) (fit : b.first.val + codes.length ≤ 2^32) :
    scan_with ops impl s b lut codes lookup ⦃ out => h.rep out (top h.k (xs ++ keys b lut 0 codes.val)) ⦄ := by
  unfold scan_with
  refine WP.spec_bind (cutoff_rank_spec b lut params) ?_
  rintro ⟨shift,d⟩ prepared
  have bounded : ∀ w ∈ h.tip s, |w.negative.val| ≤ scoreLimit := by
    intro w hw
    exact (prior _ ((provenance _ _).subset (tip_mem h rep hw))).1
  rw [h.peek _ _ rep]
  simp
  refine WP.spec_bind (prepared _ bounded) ?_
  intro limit ready
  simpa using loop h b lut impl lookup same shift d params prepared codes.len 0#usize codes s limit xs rep ready
    prior (by simp) (by simpa using fit)

theorem scan_page_spec (h : Heap ops) (s : T) (xs : List RankKey) (b : Batch)
    (lut : Table I8) (codes : Slice Code) (params : ValidParams b.bias.val b.step.val)
    (rep : h.rep s (top h.k xs)) (prior : Prior b 0 xs) (fit : b.first.val + codes.length ≤ 2^32) :
    scan_page ops s b lut codes ⦃ out => h.rep out (top h.k (xs ++ keys b lut 0 codes.val)) ⦄ := by
  exact scan_with_spec h s xs b lut codes Scalar.Insts.Omnipotent_indexSearchLookup ()
    (fun _ => rfl) params rep prior fit

-- The independent catalog computes the maximum over exact entries. The
-- construction proof instead characterizes the scale by minimality.
private theorem raw_step {q : Query} {books : Books} {k : I32} {lut : Table I8} {t : Table I32}
    (valid : ValidLut q books k lut t) : Catalog.rawStep q books = k.val := by
  let peak := (Finset.range 32).sup fun i =>
    (Finset.range 256).sup fun j => (exactEntry q books i j).natAbs
  have pos := valid.scale.1
  have upper : peak ≤ 127 * k.val.toNat := by
    refine Finset.sup_le fun i hi => Finset.sup_le fun j hj => ?_
    have hi' := Finset.mem_range.mp hi
    have hj' := Finset.mem_range.mp hj
    have := abs_le.mp (valid.covers i j hi' hj' (by omega))
    omega
  change ((max 1 ((peak + 126) / 127) : Nat) : Int) = k.val
  apply le_antisymm (by omega)
  apply valid.minimal _ (by omega)
  intro i j hi hj _
  have e : (exactEntry q books i j).natAbs ≤ peak :=
    le_trans (Finset.le_sup (f := fun j => (exactEntry q books i j).natAbs) (Finset.mem_range.mpr hj))
      (Finset.le_sup (f := fun i => (Finset.range 256).sup fun j => (exactEntry q books i j).natAbs)
        (Finset.mem_range.mpr hi))
  rw [abs_le]; omega

theorem catalog_key (q : Query) (l : Catalog.Leaf) (b : Batch) (lut : Table I8)
    (raw : I32) (scratch : Table I32) (valid : ValidLut q l.bundle.books raw lut scratch)
    (slot : b.slot.val = l.slot)
    (bias : b.bias.val = dotPrefix q l.cluster.center 256 * 2^(14-l.bundle.centerBits.val))
    (step : b.step.val = raw.val * 2^(14-l.bundle.bookBits.val)) (i : Nat) (code : Code) :
    pageKey b lut i code = Catalog.key (Catalog.pqScore q l code) l.slot (b.first.val+i) := by
  have total : lookupSum lut code = ∑ j ∈ Finset.range 32,
      (exactEntry q l.bundle.books j (column code j).val + raw.val / 2) / raw.val := by
    apply Finset.sum_congr rfl
    intro j hj
    have hr := Finset.mem_range.mp hj
    have hc := (column code j).isLt
    rw [← valid.scratch j _ hr hc (by omega)]
    exact valid.rounded j _ hr hc (by omega)
  simp only [pageKey, Catalog.key, Catalog.pqScore, raw_step valid, ← total, slot, bias, step]
  rw [mul_comm (raw.val * _) (lookupSum lut code), ← mul_assoc (lookupSum lut code)]

-- The link to a logical leaf is supplied by the caller. The scale, lookup
-- arithmetic, cutoff schedule, row numbering and Top-K update are checked here.
theorem catalog_page (h : Heap ops) (s : T) (xs : List RankKey) (q : Query) (l : Catalog.Leaf)
    (b : Batch) (codes : Slice Code) (lut : Table I8) (raw : I32) (scratch : Table I32)
    (valid : ValidLut q l.bundle.books raw lut scratch) (slot : b.slot.val = l.slot)
    (bias : b.bias.val = dotPrefix q l.cluster.center 256 * 2^(14-l.bundle.centerBits.val))
    (step : b.step.val = raw.val * 2^(14-l.bundle.bookBits.val))
    (rep : h.rep s (top h.k xs)) (prior : Prior b 0 xs) (fit : b.first.val + codes.length ≤ 2^32) :
    scan_page ops s b lut codes ⦃ out => h.rep out (top h.k (xs ++
      codes.val.zipIdx.map fun (c,i) => Catalog.key (Catalog.pqScore q l c) l.slot (b.first.val+i))) ⦄ := by
  obtain ⟨p, hp, lo, hi⟩ := WP.spec_exists (dot_spec q l.cluster.center)
  have params : ValidParams b.bias.val b.step.val := by
    rw [bias, step, ← hp]
    exact scaled_bounds _ _ _ _ (abs_le.mpr ⟨lo, hi⟩) valid.scale
  simpa only [keys, catalog_key q l b lut raw scratch valid slot bias step] using
    scan_page_spec h s xs b lut codes params rep prior fit

-- heapless exposes a multiset, not an ordered array. Only its primitive
-- maximum, push and replace contracts are needed by the extracted adapter.
structure Queue (raw : MaxQueue T) where
  limit : Usize
  positive : 0 < limit.val
  items : T → List RankKey
  valid : T → Prop
  length : ∀ s, valid s → ∃ n, raw.len s = ok n ∧ n.val = (items s).length
  capacity : ∀ s, valid s → raw.capacity s = ok limit
  peak : T → Option Rank
  maximum : ∀ s, valid s → (items s).length = limit.val → ∃ r,
    peak s = some r ∧ raw.maximum s = ok r ∧ ((items s).insertionSort (· ≤ ·)).getLast? = some (rankKey r)
  push : ∀ s r, valid s → (items s).length < limit.val → raw.push_rank s r ⦃ out =>
    valid out ∧ (items out).Perm (rankKey r :: items s) ⦄
  replace : ∀ s r, valid s → (items s).length = limit.val → raw.replace_max s r ⦃ out =>
    valid out ∧ (items out).Perm (rankKey r :: ((items s).insertionSort (· ≤ ·)).dropLast) ⦄

variable {raw : MaxQueue T}

def Queue.heap (a : Queue raw) : Heap (Frontier.Blanket raw) where
  k := a.limit.val
  rep s xs := a.valid s ∧ (a.items s).length ≤ a.limit.val ∧ (a.items s).insertionSort (· ≤ ·) = xs
  tip s := if (a.items s).length < a.limit.val then none else a.peak s
  peek := by
    rintro s _ ⟨valid,le,rfl⟩
    obtain ⟨n,hn,len⟩ := a.length s valid
    simp only [Frontier.Blanket.worst,hn,a.capacity s valid,bind_ok]
    by_cases lt : (a.items s).length < a.limit.val
    · simp [lt,len]
    obtain ⟨r,peak,read,_⟩ := a.maximum s valid (by omega)
    simp [lt,len,peak,read]
  shape := by
    rintro s _ ⟨valid,le,rfl⟩
    by_cases lt : (a.items s).length < a.limit.val
    · simp [lt]
    · obtain ⟨r,peak,_,last⟩ := a.maximum s valid (by omega)
      simp [lt,peak,last]; omega
  push := by
    rintro s _ r ⟨valid,le,rfl⟩
    obtain ⟨n,hn,len⟩ := a.length s valid
    simp only [Frontier.Blanket.accept,hn,a.capacity s valid,bind_ok,List.length_insertionSort]
    split
    · have lt : (a.items s).length < a.limit.val := by scalar_tac
      rw [ite_eq_left lt]
      refine WP.spec_mono (a.push s r valid lt) ?_
      rintro out ⟨good,perm⟩
      refine ⟨good,by rw [perm.length_eq,List.length_cons]; omega,?_⟩
      exact List.Perm.eq_of_pairwise (fun _ _ _ _ => le_antisymm) (List.pairwise_insertionSort _ _)
        ((List.pairwise_insertionSort _ _).orderedInsert _)
        ((List.perm_insertionSort _ _).trans (perm.trans (((List.perm_insertionSort _ _).cons _).symm.trans
          (List.perm_orderedInsert _ _ _).symm)))
    · have full : (a.items s).length = a.limit.val := by scalar_tac
      rw [ite_eq_right (by omega)]
      refine WP.spec_mono (a.replace s r valid full) ?_
      rintro out ⟨good,perm⟩
      have pos := a.positive
      refine ⟨good,by rw [perm.length_eq]; simp; omega,?_⟩
      exact List.Perm.eq_of_pairwise (fun _ _ _ _ => le_antisymm) (List.pairwise_insertionSort _ _)
        (((List.pairwise_insertionSort _ _).sublist (List.dropLast_sublist _)).orderedInsert _)
        ((List.perm_insertionSort _ _).trans (perm.trans (List.perm_orderedInsert _ _ _).symm))

-- A constructive witness rules out a contradictory or empty heap contract.
-- It is not an implementation model of heapless's memory layout.
theorem heap_witness (k : Nat) (positive : 0 < k) :
    ∃ (f : Frontier (List Rank)) (h : Heap f), h.k = k ∧ h.rep [] [] := by
  let tip := fun xs : List Rank => if xs.length < k then none else xs.getLast?
  let f : Frontier (List Rank) := {
    worst := fun xs => ok ((tip xs).map Rank.negative)
    accept := fun xs x => ok (List.orderedInsert (fun a b => rankKey a ≤ rankKey b) x
      (if xs.length < k then xs else xs.dropLast)) }
  refine ⟨f, ⟨k, fun s xs => s.length ≤ k ∧ s.map rankKey = xs, tip, fun _ _ _ => rfl,
    ?_, ?_⟩, rfl, Nat.zero_le _, rfl⟩
  · rintro s _ ⟨le, rfl⟩
    by_cases partialHeap : s.length < k
    · simp [tip, partialHeap]
    · cases last : s.getLast? with
      | none => rw [List.getLast?_eq_none_iff] at last; simp [last, positive] at partialHeap
      | some w => simp [tip, partialHeap, List.getLast?_map, last]; omega
  · rintro s _ r ⟨le, rfl⟩
    simp only [f, WP.spec_ok, List.orderedInsert_length, List.length_map]
    rw [List.map_orderedInsert _ (· ≤ ·) rankKey _ _ (by intros; rfl)]
    split <;> simp [List.map_dropLast] <;> omega

#print axioms heap_witness
#print axioms catalog_page
#print axioms catalog_key
#print axioms scan_with_spec
#print axioms scan_page_spec
end Omnipotent.Page
