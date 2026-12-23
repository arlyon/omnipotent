import Layout
import TopK
open Aeneas Aeneas.Std Result omnipotent_index omnipotent_index.storage
namespace Omnipotent.Storage

-- FV-01 bounds the code arena's base by 133168. Rows and storage addresses
-- remain distinct: a 32-bit row number need not have a 32-bit byte address.
def addr (base : U64) (row : U32) := base.val + 32 * row.val

def CoversRow (base : U64) (row : U32) (start stop : Nat) : Prop :=
  start ≤ addr base row ∧ addr base row + 32 ≤ stop ∧ stop ≤ start + 8192

theorem trim_spec (s : Span) (left : U64) (hs : s.first.val < s.end.val) :
    trim s left ⦃ rest out => out.first = s.first ∧ out.slot = s.slot ∧ out.leaf = s.leaf ∧
      out.bias = s.bias ∧ out.end.val = min s.end.val (s.first.val + left.val) ∧
      rest.val + (out.end.val - s.first.val) = left.val ∧
      (0 < left.val → s.first.val < out.end.val) ⦄ := by
  simp only [trim, lift]
  step*
  simp_all [UScalar.cast_val_eq]
  scalar_tac

@[step] theorem address_spec (base : U64) (row : U32) (hb : base.val ≤ 133168) :
    address base row ⦃ pos => pos.val = addr base row ∧ pos.val < 2^38 ⦄ := by
  simp only [address, lift]
  step*
  unfold addr
  scalar_tac

theorem direct_spec (s : Span) (base : U64) (hb : base.val ≤ 133168)
    (hs : s.first.val < s.end.val) :
    direct s base ⦃ r => r.start.val = addr base s.first ∧
      r.end.val = min (addr base s.end) (r.start.val + 8192) ∧
      CoversRow base s.first r.start.val r.end.val ⦄ := by
  simp only [direct, PAGE, lift]
  step*
  unfold CoversRow addr at *
  scalar_tac

private theorem floor_spec (pos block : U64) (hb : 0 < block.val) :
    sector pos block ⦃ x => x.val = pos.val / block.val * block.val ∧
      x.val ≤ pos.val ∧ pos.val < x.val + block.val ⦄ := by
  have h := Nat.div_mul_le_self pos.val block.val
  have hm := Nat.mod_lt pos.val hb
  rw [Nat.mod_eq_sub_div_mul] at hm
  unfold sector
  step*
  scalar_tac

@[step] private theorem ceil_spec (pos block : U64) (hb : 0 < block.val)
    (hs : block.val ≤ 4096) (hp : pos.val < 2^38) :
    sector_end pos block ⦃ x => pos.val ≤ x.val ∧ x.val < pos.val + block.val ⦄ := by
  unfold sector_end
  step with core.num.U64.div_ceil.spec_bounds
  step*
  scalar_tac

-- Every same-slot span still pending ends after the first requested row.
-- Neither the size of a seek gap nor the cost model may invalidate that row.
private theorem grow_spec (spans : Slice Span) (base block : U64) (slot : U16)
    (cap gap stop : U64) (i : Usize) (need : Nat) (hb : base.val ≤ 133168)
    (hblock : 0 < block.val) (hpage : block.val ≤ 4096) (hs : need ≤ stop.val)
    (order : ∀ s ∈ spans.val, s.slot = slot → need ≤ addr base s.end) :
    plan_loop spans base block slot cap gap stop i ⦃ out => need ≤ out.val ⦄ := by
  rw [plan_loop]
  split
  · have hi : i.val < spans.length := by scalar_tac
    step as ⟨s, h⟩
    have mem : s ∈ spans.val := h ▸ List.getElem_mem _
    split
    · simpa using hs
    split
    · simpa using hs
    have same : s.slot = slot := by scalar_tac
    have hnext := order s mem same
    step
    step
    split
    · simpa using hs
    step with floor_spec
    simp [lift]
    split
    · simpa using hs
    step
    step
    step
    apply grow_spec spans base block slot cap gap _ _ need hb hblock hpage _ order
    omega
  · simpa using hs
termination_by spans.length - i.val
decreasing_by scalar_tac

theorem plan_spec (spans : Slice Span) (base extent block : U64) (cost : ReadCost)
    (nonempty : 0 < spans.length) (hb : base.val ≤ 133168)
    (hblock : 0 < block.val) (hpage : block.val ≤ 4096)
    (first : Span) (hf : spans.val[0] = first) (hs : first.first.val < first.end.val)
    (he : addr base first.end ≤ extent.val)
    (order : ∀ s ∈ spans.val, s.slot = first.slot → first.end.val ≤ s.end.val) :
    plan spans base extent block cost ⦃ r =>
      CoversRow base first.first r.start.val r.end.val ∧ r.end.val ≤ extent.val ∧
      r.start.val % block.val = 0 ⦄ := by
  have need : addr base first.first + 32 ≤ addr base first.end := by unfold addr; omega
  have hgap : cost.mbps.val * cost.seek_us.val < 2^64 := by
    exact lt_of_le_of_lt (Nat.mul_le_mul (show cost.mbps.val ≤ 4294967295 by scalar_tac)
      (show cost.seek_us.val ≤ 4294967295 by scalar_tac)) (by decide)
  simp only [plan, lift, PAGE]
  step as ⟨s, hfirst⟩
  have eq : s = first := hfirst.trans hf
  rw [eq]
  step
  step with floor_spec
  step
  step
  step
  step
  step with grow_spec
  · intro s mem slot
    have := order s mem slot
    rw [i5_post]
    unfold addr
    omega
  · refine ⟨?_, ?_, ?_⟩
    · unfold CoversRow; scalar_tac
    · scalar_tac
    · rw [start_post, Nat.mul_mod_left]

theorem chunk_spec (s : Span) (base start : U64) (len : Usize)
    (hb : base.val ≤ 133168) (hs : s.first.val < s.end.val)
    (hw : CoversRow base s.first start.val (start.val + len.val)) :
    chunk s base start len ⦃ pair next =>
      let n := pair.1.val
      let bytes := pair.2
      0 < n ∧ s.first.val + n ≤ s.end.val ∧ next.first.val = s.first.val + n ∧
      next = {s with first := next.first} ∧ start.val + bytes.start.val = addr base s.first ∧
      bytes.end.val = bytes.start.val + 32 * n ∧ bytes.end.val ≤ len.val ∧
      (next.first.val = s.end.val ∨ len.val < bytes.end.val + 32) ⦄ := by
  obtain ⟨lo, hi, bound⟩ := hw
  unfold chunk
  step as ⟨pos, hp, _⟩
  step as ⟨delta, hd, _⟩
  have hcast := UScalar.cast_val_mod_pow_of_inBounds_eq .Usize delta (by scalar_tac)
  step as ⟨off, hoff⟩
  have ho : off.val = delta.val := by rw [hoff, hcast]
  step
  step
  step as ⟨available, hav⟩
  have hc := UScalar.cast_val_mod_pow_of_inBounds_eq .U32 available (by scalar_tac)
  step*
  scalar_tac

-- Derive the planner's numeric premises from the directory proofs, not from
-- a duplicate formula for file layout.
theorem directory_window (d : omnipotent_format.bundle.Directory) (s : Span)
    (hc : Layout.clusters d.header ≤ 256) (hr : d.rows.val < 2^32) (hs : s.end.val ≤ d.rows.val) :
    d.codes_offset ⦃ base => d.index_end ⦃ extent => base.val ≤ 133168 ∧
      base.val + 32 * s.end.val ≤ extent.val ⦄ ⦄ := by
  refine WP.spec_mono (Layout.codes_spec d hc) ?_
  rintro base ⟨hb, bound⟩
  refine WP.spec_mono (Layout.passages_spec d hc hr) ?_
  rintro extent ⟨he, _⟩
  rw [hb] at bound ⊢
  rw [he]
  unfold Layout.passages Layout.norms Layout.vectors
  omega

-- A second list can use the same page only when it follows the completed
-- list in the same slot and its first whole row is already in the page.
theorem reuse_window (s next : Span) (base : U64) (start stop : Nat)
    (page : CoversRow base s.first start stop) (ordered : s.first.val ≤ next.first.val)
    (fits : addr base next.first + 32 ≤ stop) : CoversRow base next.first start stop := by
  unfold CoversRow addr at *
  omega

-- Expand logical rows independently of byte addressing or page boundaries.
abbrev Row := U16 × Nat

def rows (slot : U16) (first count : Nat) : List Row :=
  (List.range' first count).map (slot, ·)

def selected : List Span → List Row
  | [] => []
  | s :: ss => rows s.slot s.first.val (s.end.val - s.first.val) ++ selected ss

private theorem split_rows (slot : U16) (first count n : Nat) (hn : n ≤ count) :
    rows slot first n ++ rows slot (first + n) (count - n) = rows slot first count := by
  unfold rows
  rw [← List.map_append]
  have split := List.range'_append (s := first) (m := n) (n := count - n) (step := 1)
  rw [one_mul, Nat.add_sub_of_le hn] at split
  rw [split]

-- Model the budget loop's fold over the extracted trim operation. The
-- resulting prefix is taken in relevance order, prior to the physical sort.
def budget : List Span → U64 → Result (List Span)
  | [], _ => ok []
  | s :: ss, left => do
    if left = 0#u64 then ok [] else
      let (rest, out) ← trim s left
      let tail ← budget ss rest
      ok (out :: tail)

theorem budget_spec (spans : List Span) (left : U64)
    (valid : ∀ s ∈ spans, s.first.val < s.end.val) :
    budget spans left ⦃ out => selected out = (selected spans).take left.val ∧
      ∀ s ∈ out, s.first.val < s.end.val ⦄ := by
  induction spans generalizing left with
  | nil => simp [budget, selected]
  | cons s ss ih =>
    rw [budget]
    split
    · subst left; simp [selected]
    have pos : 0 < left.val := by scalar_tac
    have hs := valid s (by simp)
    refine WP.spec_bind (trim_spec s left hs) ?_
    rintro ⟨rest, out⟩ ⟨hf, hslot, _, _, he, hr, ho⟩
    refine WP.spec_bind (ih rest (fun x hx => valid x (by simp [hx]))) ?_
    rintro tail ⟨ht, hv⟩
    rw [WP.spec_ok]
    constructor
    · rw [selected, selected, ht, hf, hslot, List.take_append]
      let n := out.end.val - s.first.val
      have hn : n ≤ s.end.val - s.first.val := by unfold n; omega
      have hl : (rows s.slot s.first.val (s.end.val - s.first.val)).length = s.end.val - s.first.val := by
        simp [rows]
      rw [hl, show left.val - (s.end.val - s.first.val) = rest.val by omega]
      congr 1
      by_cases full : s.end.val - s.first.val ≤ left.val
      · rw [List.take_of_length_le (by omega), show out.end.val = s.end.val by omega]
      · rw [show out.end.val - s.first.val = left.val by omega,
          ← split_rows s.slot s.first.val (s.end.val - s.first.val) left.val (by omega),
          List.take_append_of_le_length (by simp [rows]), List.take_of_length_le (by simp [rows])]
    · exact List.forall_mem_cons.mpr ⟨by rw [hf]; exact ho pos, hv⟩

-- The number of remaining logical rows strictly decreases even when a page
-- ends mid-span. This measure does not count padding, gaps or metadata.
theorem progress (s : Span) (ss : List Span) (base start : U64) (len : Usize)
    (hb : base.val ≤ 133168) (hs : s.first.val < s.end.val)
    (hw : CoversRow base s.first start.val (start.val + len.val)) :
    chunk s base start len ⦃ _ next =>
      (selected (if next.first = s.end then ss else next :: ss)).length <
        (selected (s :: ss)).length ⦄ := by
  refine WP.spec_mono (chunk_spec s base start len hb hs hw) ?_
  rintro ⟨⟨n, bytes⟩, next⟩ ⟨pos, limit, advance, fields, _⟩
  change 0 < n.val at pos
  change next.first.val = s.first.val + n.val at advance
  have he : next.end = s.end := by rw [fields]
  simp only [WP.uncurry'_pair]
  split
  · simp only [selected, rows, List.length_append, List.length_map, List.length_range']
    omega
  · simp only [selected, rows, List.length_append, List.length_map, List.length_range', he, advance]
    exact Nat.add_lt_add_right (by omega) _

-- A job is the exact callback payload plus the destination chosen by the
-- kernel. Derive its row count from the byte slice, not the stats counter.
structure Job where
  worker : Nat
  batch : search.Batch
  bytes : core.ops.range.Range Usize
  more : Bool

def Job.count (j : Job) := (j.bytes.end.val - j.bytes.start.val) / 32
def Job.rows (j : Job) := Storage.rows j.batch.slot j.batch.first.val j.count

def seen (jobs : List Job) := jobs.flatMap Job.rows

abbrev Send (T : Type) := core.ops.function.FnMut T (search.Batch × core.ops.range.Range Usize × Bool) Unit

-- One invocation submits its arguments to one queue (possibly the local
-- scorer). The extracted driver must prove the number and content of calls.
structure Delivery {T : Type} (send : Send T) (t : T) (len : Usize) where
  log : T → List Job
  submit : ∀ b (bytes : core.ops.range.Range Usize) more,
    bytes.start.val ≤ bytes.end.val → bytes.end.val ≤ len.val →
    send.call_mut t (b,bytes,more) ⦃ _ out =>
      ∃ worker, log out = log t ++ [⟨worker,b,bytes,more⟩] ⦄

theorem dispatch_spec {T : Type} {send : Send T} {t : T} {len : Usize} (delivery : Delivery send t len)
    (s : Span) (base start : U64) (step : I64) (fits : Bool)
    (hb : base.val ≤ 133168) (hs : s.first.val < s.end.val)
    (win : CoversRow base s.first start.val (start.val + len.val)) :
    search.dispatch_chunk send s base start len step fits t ⦃ result next out =>
      let n := result.1.val
      0 < n ∧ s.first.val + n ≤ s.end.val ∧ next.first.val = s.first.val + n ∧
      next = {s with first := next.first} ∧
      result.2 = (if next.first = s.end then fits else false) ∧
      ∃ j, delivery.log out = delivery.log t ++ [j] ∧ j.batch = ⟨s.slot,s.first,s.bias,step⟩ ∧
        j.more = result.2 ∧ start.val + j.bytes.start.val = addr base s.first ∧
        j.bytes.end.val = j.bytes.start.val + 32*n ∧ j.bytes.end.val ≤ len.val ∧
        j.rows = rows s.slot s.first.val n ⦄ := by
  unfold search.dispatch_chunk
  refine WP.spec_bind (chunk_spec s base start len hb hs win) ?_
  rintro ⟨⟨n,bytes⟩,next⟩ ⟨pos,limit,advance,fields,atByte,width,bound,_⟩
  have same : next.end = s.end := by rw [fields]
  change bytes.end.val = bytes.start.val + 32 * n.val at width
  have more : (if next.first = next.end then ok fits else ok false) ⦃ flag =>
      flag = (if next.first = s.end then fits else false) ⦄ := by
    rw [same]; split <;> simp
  refine WP.spec_bind more ?_
  intro flag hf
  refine WP.spec_bind (delivery.submit _ bytes _ (by omega) bound) ?_
  rintro ⟨_,out⟩ ⟨worker,added⟩
  apply (WP.spec_ok ((n,flag),next,out)).mpr
  refine ⟨pos,limit,advance,fields,hf,⟨worker,_,bytes,flag⟩,added,rfl,rfl,atByte,width,bound,?_⟩
  simp [Job.rows,Job.count,width]

-- Each transition records what the dispatcher actually emitted. It may use
-- a different delivery adapter for each borrowed, shared or owned window.
inductive Scan (base : U16 → U64) : List Span → List Job → Prop where
  | done : Scan base [] []
  | visit {s : Span} {ss : List Span} {start : U64} {len : Usize} {step : I64} {fits : Bool}
      {result : U32 × Bool} {next : Span} {tail : List Job} {T : Type} {send : Send T}
      (t out : T) (delivery : Delivery send t len)
      (hb : (base s.slot).val ≤ 133168) (hs : s.first.val < s.end.val)
      (win : CoversRow (base s.slot) s.first start.val (start.val + len.val))
      (run : search.dispatch_chunk send s (base s.slot) start len step fits t = ok (result,next,out))
      (more : Scan base (if next.first = s.end then ss else next :: ss) tail) :
      Scan base (s :: ss) ((delivery.log out).drop (delivery.log t).length ++ tail)

def Fits (jobs : List Job) := ∀ j ∈ jobs, j.batch.first.val + j.count ≤ 2^32

theorem scan_spec {base : U16 → U64} {spans : List Span} {jobs : List Job}
    (scan : Scan base spans jobs) : seen jobs = selected spans ∧ Fits jobs := by
  induction scan with
  | done => simp [seen,selected,Fits]
  | @visit s ss start len step fits result next tail T send t out delivery hb hs win run _ ih =>
    have h := dispatch_spec delivery s (base s.slot) start step fits hb hs win
    rw [run, WP.spec_ok] at h
    obtain ⟨_,limit,advance,fields,_,j,added,batch,_,_,width,_,job⟩ := h
    obtain ⟨n,more⟩ := result
    change j.rows = rows s.slot s.first.val n.val at job
    change next.first.val = s.first.val + n.val at advance
    change s.first.val + n.val ≤ s.end.val at limit
    rw [added,List.drop_left,List.singleton_append]
    have good : j.batch.first.val + j.count ≤ 2^32 := by
      change j.bytes.end.val = j.bytes.start.val + 32 * n.val at width
      have upper : s.end.val < 2^32 := s.end.bv.isLt
      simp [batch,Job.count,width]; omega
    refine ⟨?_,List.forall_mem_cons.mpr ⟨good,ih.2⟩⟩
    rw [seen,List.flatMap_cons,job,← seen,ih.1,selected]
    split
    · rename_i eq
      rw [eq] at advance
      rw [show s.end.val - s.first.val = n.val by omega]
    · rw [fields, selected, ← List.append_assoc]
      simp only [advance, show s.end.val - (s.first.val + n.val) = s.end.val - s.first.val - n.val by omega]
      rw [split_rows _ _ _ _ (by omega)]

theorem coverage {base : U16 → U64} {relevant physical : List Span} {jobs : List Job}
    (valid : ∀ s ∈ relevant, s.first.val < s.end.val) (bytes : Nat) (left : U64)
    (hl : left.val = bytes / 32) (trimmed : List Span) (run : budget relevant left = ok trimmed)
    (order : physical.Perm trimmed) (scan : Scan base physical jobs) :
    (seen jobs).Perm ((selected relevant).take (bytes / 32)) ∧ (seen jobs).length * 32 ≤ bytes := by
  have h := budget_spec relevant left valid
  rw [run, WP.spec_ok] at h
  have perm : (selected physical).Perm (selected trimmed) := by
    clear run scan h
    induction order with
    | nil => exact .nil
    | cons s _ ih => exact ih.append_left _
    | swap a b ss =>
      simp only [selected, ← List.append_assoc]
      exact List.perm_append_comm.append_right _
    | trans _ _ h₁ h₂ => exact h₁.trans h₂
  rw [(scan_spec scan).1]
  rw [h.1, hl] at perm
  refine ⟨perm, ?_⟩
  rw [perm.length_eq, List.length_take]
  omega

#print axioms progress
#print axioms dispatch_spec
#print axioms trim_spec
#print axioms address_spec
#print axioms direct_spec
#print axioms plan_spec
#print axioms chunk_spec
#print axioms directory_window
#print axioms reuse_window
#print axioms budget_spec
#print axioms scan_spec
#print axioms coverage
end Omnipotent.Storage
