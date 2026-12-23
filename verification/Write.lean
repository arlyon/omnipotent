import Read
import Stream
open Aeneas Aeneas.Std Result stream
namespace Omnipotent.V2

variable {S T E : Type}
abbrev Groups (T : Type) := Slice (alloc.vec.Vec T)

-- Observable callback state, with norms represented by their little-endian bytes.
structure Writer where
  bytes : Stream := []
  offset : Nat := 0
  arena : Nat := 0
  norms : Stream := []
  deriving Inhabited

abbrev Action := Writer → Writer

def put (bs : Stream) (s : Writer) : Writer := {s with bytes := s.bytes ++ bs}
def clusterEnd (v : Views) (n : Nat) (s : Writer) : Writer :=
  let stop := s.offset + n
  {s with offset := stop, bytes := s.bytes ++ v.word.encode (narrow .U32 stop)}
def articleEnd (v : Views) (n : Nat) (s : Writer) : Writer :=
  let stop := s.arena + n
  {s with arena := stop, bytes := s.bytes ++ v.wide.encode (narrow .U64 stop)}
def vector (v : Views) (r : Catalog.Row) (s : Writer) : Writer :=
  {s with bytes := s.bytes ++ v.vector.encode r.vector, norms := s.norms ++ v.word.encode r.norm}

-- One local callback step. No cumulative endpoints or completed norm column
-- are supplied by the contract. Failed writes do not publish the file.
def action (v : Views) (b : Catalog.Bundle) (row : T → Catalog.Row) : stream.Part T → Action
  | .Header => put (v.header.encode (header b))
  | .ClusterZero => put (v.word.encode 0#u32)
  | .Indexed .ClusterEnd i => ((sizes b.clusters).map (clusterEnd v))[i.val]!
  | .Indexed .CenterNorm i => (b.clusters.map (put ∘ v.word.encode ∘ Catalog.Cluster.norm))[i.val]!
  | .Padding => put (padding b.clusters.length)
  | .Centers => put (b.clusters.flatMap (v.vector.encode ∘ Catalog.Cluster.center))
  | .Books => put (v.book.encode b.books)
  | .Row .Code x => put (v.code.encode (row x).code)
  | .Row .Vector x => vector v (row x)
  | .Norms => fun s => put s.norms s
  | .Row .Passage x => put (v.passage.encode (row x).passage)
  | .OffsetZero => put (v.wide.encode 0#u64)
  | .Indexed .ArticleEnd i => ((b.articles.map List.length).map (articleEnd v))[i.val]!
  | .Indexed .Article i => (b.articles.map put)[i.val]!

variable {f : Emit S T E} {state : S → Writer} {part : stream.Part T → Action}

def Emitted (state : S → Writer) (s : S) (actions : List Action) (res : core.result.Result Unit E) (s' : S) :=
  match res with
  | .Ok _ => state s' = actions.foldl (fun w (a : Action) => a w) (state s)
  | .Err _ => True

def count (b : Catalog.Bundle) : stream.Field → Nat
  | .ClusterEnd | .CenterNorm => b.clusters.length
  | .ArticleEnd | .Article => b.articles.length

def InRange (b : Catalog.Bundle) : stream.Part T → Prop
  | .Indexed field i => i.val < count b field
  | _ => True

private def Sink (f : Emit S T E) (state : S → Writer) (b : Catalog.Bundle) (part : stream.Part T → Action) :=
  ∀ s p, InRange b p → f.emit s p ⦃ r next => Emitted state s [part p] r next ⦄

variable {bundle : Catalog.Bundle}

local macro "emit_step" spec:term "as" next:ident eq:ident : tactic => `(tactic| (
  refine WP.spec_bind $spec ?_
  rintro ⟨res, $next⟩ post
  cases res
  case Err =>
    step* <;> simp_all [Emitted]
  step as ⟨cf,hcf⟩
  rw [hcf]
  try dsimp only [lift]
  simp only [WP.uncurry'_pair, Emitted, List.foldl_cons, List.foldl_nil] at post
  have $eq := post
  clear post))

private theorem group_spec (sink : Sink f state bundle part) (xs : Slice T) (col : Column) (s : S) (i : Usize) :
    group_loop f xs col s i ⦃ r out => Emitted state s
      ((xs.val.drop i.val).map (fun x => part (.Row col x))) r out ⦄ := by
  rw [group_loop]
  split
  · have lt : i.val < xs.val.length := by scalar_tac
    step as ⟨x,hx⟩
    emit_step (sink s (.Row col x) trivial) as next he
    step as ⟨j,hj⟩
    refine WP.spec_mono (group_spec sink xs col next j) ?_
    rintro ⟨r, out⟩ post
    rw [List.drop_eq_getElem_cons lt]
    cases r <;> simp [Emitted, he, hx, hj, -List.getElem_cons_drop] at post ⊢
    exact post
  · simp [Emitted, List.drop_eq_nil_of_le (show xs.val.length ≤ i.val by scalar_tac)]
termination_by xs.length - i.val
decreasing_by scalar_tac

private theorem rows_spec (sink : Sink f state bundle part) (gs : Groups T) (col : Column) (s : S) (i : Usize) :
    rows_loop f gs col s i ⦃ r out => Emitted state s
      (((gs.val.drop i.val).flatMap (fun g => g.val)).map (fun x => part (.Row col x))) r out ⦄ := by
  rw [rows_loop]
  split
  · have lt : i.val < gs.val.length := by scalar_tac
    step as ⟨x,hx⟩
    emit_step (group_spec sink x.deref col s 0#usize) as next he
    step as ⟨j,hj⟩
    refine WP.spec_mono (rows_spec sink gs col next j) ?_
    rintro ⟨r, out⟩ post
    rw [List.drop_eq_getElem_cons lt]
    cases r <;> simp [Emitted, he, hx, hj, alloc.vec.Vec.deref, -List.getElem_cons_drop] at post ⊢
    exact post
  · simp [Emitted, List.drop_eq_nil_of_le (show gs.val.length ≤ i.val by scalar_tac)]
termination_by gs.length - i.val
decreasing_by scalar_tac

private theorem indexed_spec (sink : Sink f state bundle part) (n : Usize) (field : stream.Field)
    (size : n.val = count bundle field) (s : S)
    (i : Usize) (le : i.val ≤ n.val) :
    indexed_loop f n field s i ⦃ r out => Emitted state s
      ((List.range' i.val (n.val-i.val)).map fun j => part (.Indexed field (narrow .Usize j))) r out ⦄ := by
  rw [indexed_loop]
  split
  · have valid : InRange bundle (stream.Part.Indexed (T := T) field i) := by
      change i.val < count bundle field
      rw [← size]; scalar_tac
    emit_step (sink s _ valid) as next he
    step as ⟨j,hj⟩
    refine WP.spec_mono (indexed_spec sink n field size next j (by scalar_tac)) ?_
    rintro ⟨r, out⟩ post
    have eq : narrow .Usize i.val = i := by
      rw [UScalar.eq_equiv_bv_eq, BitVec.toNat_eq]
      exact narrow_val .Usize i.val i.bv.isLt
    rw [show n.val - i.val = (n.val - j.val)+1 by scalar_tac, List.range'_succ]
    cases r <;> simp [Emitted, eq, he, hj] at post ⊢
    exact post
  · simp [Emitted, show n.val - i.val = 0 by scalar_tac]
termination_by n.val - i.val
decreasing_by scalar_tac

private theorem indexed_actions (sink : Sink f state bundle part) (n : Usize) (field : stream.Field)
    (size : n.val = count bundle field) (s : S)
    (xs : List Action) (len : xs.length = n.val) (atIndex : ∀ i, part (.Indexed field i) = xs[i.val]!) :
    indexed f n field s ⦃ r out => Emitted state s xs r out ⦄ := by
  have eq : ((List.range' 0 n.val).map fun j => part (.Indexed field (narrow .Usize j))) = xs := by
    apply List.ext_getElem (by simp [len])
    intro i hi hj
    simp only [List.getElem_map, List.getElem_range', Nat.zero_add, Nat.one_mul, atIndex]
    rw [narrow_val .Usize i (lt_trans (hj.trans_eq len) n.bv.isLt), getElem!_pos xs i hj]
  have h := indexed_spec sink n field size s 0#usize (by simp)
  simpa only [show (0#usize).val = 0 by rfl, Nat.sub_zero, eq] using h

private theorem puts {α : Type} (xs : List α) (enc : α → Stream) (s : Writer) :
    xs.foldl (fun w x => put (enc x) w) s = put (xs.flatMap enc) s := by
  induction xs generalizing s <;> simp only [List.foldl_nil, List.foldl_cons, *] <;> simp [put]

private theorem clusterEnds (v : Views) (ns : List Nat) (s : Writer) :
    ns.foldl (fun w n => clusterEnd v n w) s =
      {s with
        offset := s.offset + ns.sum
        bytes := s.bytes ++ (ends s.offset ns).flatMap (v.word.encode ∘ narrow .U32)} := by
  induction ns generalizing s <;> simp only [List.foldl_nil, List.foldl_cons, *] <;>
    simp [clusterEnd, ends, Nat.add_assoc]

private theorem articleEnds (v : Views) (ns : List Nat) (s : Writer) :
    ns.foldl (fun w n => articleEnd v n w) s =
      {s with
        arena := s.arena + ns.sum
        bytes := s.bytes ++ (ends s.arena ns).flatMap (v.wide.encode ∘ narrow .U64)} := by
  induction ns generalizing s <;> simp only [List.foldl_nil, List.foldl_cons, *] <;>
    simp [articleEnd, ends, Nat.add_assoc]

private theorem vectors (v : Views) (rs : List Catalog.Row) (s : Writer) :
    rs.foldl (fun w r => vector v r w) s =
      {s with
        bytes := s.bytes ++ rs.flatMap (v.vector.encode ∘ Catalog.Row.vector)
        norms := s.norms ++ rs.flatMap (v.word.encode ∘ Catalog.Row.norm)} := by
  induction rs generalizing s <;> simp only [List.foldl_nil, List.foldl_cons, *] <;> simp [vector]

def Source (b : Catalog.Bundle) (gs : Groups T) (docs : U32) (row : T → Catalog.Row) : Prop :=
  (gs.val.map fun g => g.val.map row) = b.clusters.map Catalog.Cluster.rows ∧ docs.val = b.articles.length

set_option maxHeartbeats 2000000 in
private theorem traversal (v : Views) (b : Catalog.Bundle) (gs : Groups T) (docs : U32) (row : T → Catalog.Row)
    (source : Source b gs docs row) (sink : Sink f state b (action v b row)) (s : S) (empty : state s = {}) :
    stream.write f gs docs s ⦃ r out => match r with
      | .Ok _ => (state out).bytes = encode v b
      | .Err _ => True ⦄ := by
  obtain ⟨groups, count⟩ := source
  have size : gs.len.val = b.clusters.length := by
    simpa [Slice.length] using congrArg List.length groups
  have data : ((gs.val.flatMap fun g => g.val).map row) = b.clusters.flatMap Catalog.Cluster.rows := by
    simpa [List.flatMap_def, List.map_flatten, Function.comp_def] using congrArg List.flatten groups
  have nd : (UScalar.cast .Usize docs).val = b.articles.length :=
    (UScalar.cast_val_mod_pow_greater_numBits_eq .Usize docs (by cases System.Platform.numBits_eq <;> simp [*])).trans count
  unfold stream.write
  emit_step (sink s .Header trivial) as a ha
  emit_step (sink a .ClusterZero trivial) as b0 hb
  emit_step (indexed_actions sink gs.len .ClusterEnd size b0 ((sizes b.clusters).map (clusterEnd v))
    (by simp [sizes, size]) (by intro; rfl)) as c hc
  emit_step (indexed_actions sink gs.len .CenterNorm size c (b.clusters.map (put ∘ v.word.encode ∘ Catalog.Cluster.norm))
    (by rw [List.length_map, size]) (by intro; rfl)) as d hd
  emit_step (sink d .Padding trivial) as e he
  emit_step (sink e .Centers trivial) as g hg
  emit_step (sink g .Books trivial) as j hj
  emit_step (rows_spec sink gs .Code j 0#usize) as k hk
  emit_step (rows_spec sink gs .Vector k 0#usize) as l hl
  emit_step (sink l .Norms trivial) as m hm
  emit_step (rows_spec sink gs .Passage m 0#usize) as p hp
  emit_step (sink p .OffsetZero trivial) as z hz
  emit_step (indexed_actions sink (UScalar.cast .Usize docs) .ArticleEnd nd z
    ((b.articles.map List.length).map (articleEnd v))
    (by rw [List.length_map, List.length_map, nd]) (by intro; rfl)) as u hu
  refine WP.spec_mono (indexed_actions sink _ .Article nd u (b.articles.map put)
    (by rw [List.length_map, nd]) (by intro; rfl)) ?_
  rintro ⟨r,out⟩ post
  cases r with
  | Err _ => trivial
  | Ok _ =>
    simp only [WP.uncurry'_pair, Emitted, hu, hz, hp, hm, hl, hk, hj, hg, he, hd, hc, hb, ha,
      empty, action, show (0#usize).val = 0 by rfl, List.drop_zero] at post
    have col (act : Catalog.Row → Action) := congrArg (List.map act) data
    simp only [List.map_map, Function.comp_def] at col
    simp only [col (fun x => put (v.code.encode x.code)), col (vector v),
      col (fun x => put (v.passage.encode x.passage)), List.foldl_map, Function.comp_def,
      clusterEnds, vectors, puts] at post
    rw [← List.foldl_map (f := List.length) (g := fun w n => articleEnd v n w), articleEnds] at post
    simp only [WP.uncurry'_pair, post, put, encode, directory, v.headerLayout, List.flatMap_cons,
      List.append_assoc, List.nil_append, ← List.flatMap_def, List.flatMap_map, Function.comp_def,
      List.flatMap_id']

-- Adapter operations do not see the running counters or own the norm buffer.
variable {O : Type}

def Appends (bytes : O → Stream) (s : O) (chunk : Stream)
    (call : Result (core.result.Result Unit E × O)) :=
  call ⦃ r out => match r with
    | .Ok _ => bytes out = bytes s ++ chunk
    | .Err _ => True ⦄

structure Adapter (io : Output O T E) (bytes : O → Stream) (v : Views) (b : Catalog.Bundle)
    (row : T → Catalog.Row) : Prop where
  raw : ∀ s (bs : Slice U8), Appends bytes s bs.val (io.bytes s bs)
  header : ∀ s, Appends bytes s (v.header.encode (V2.header b)) (io.header s)
  cluster : ∀ s (i : Usize), i.val < b.clusters.length → io.cluster_len s i ⦃ r => match r with
    | .Ok n => n.val = (sizes b.clusters)[i.val]!
    | .Err _ => True ⦄
  center : ∀ s (i : Usize), i.val < b.clusters.length → io.center_norm s i ⦃ n =>
    n = (b.clusters.map Catalog.Cluster.norm)[i.val]! ⦄
  padding : ∀ s, Appends bytes s (V2.padding b.clusters.length) (io.padding s)
  centers : ∀ s, Appends bytes s (b.clusters.flatMap (v.vector.encode ∘ Catalog.Cluster.center)) (io.centers s)
  books : ∀ s, Appends bytes s (v.book.encode b.books) (io.books s)
  code : ∀ s x, Appends bytes s (v.code.encode (row x).code) (io.code s x)
  vector : ∀ s x, io.vector s x ⦃ r out => match r with
    | .Ok n => bytes out = bytes s ++ v.vector.encode (row x).vector ∧ n = (row x).norm
    | .Err _ => True ⦄
  norms : ∀ s (ns : Slice (Aeneas.Std.Array U8 4#usize)),
    Appends bytes s (ns.val.flatMap fun a => a.val) (io.norms s ns)
  passage : ∀ s x, Appends bytes s (v.passage.encode (row x).passage) (io.passage s x)
  length : ∀ s (i : Usize), i.val < b.articles.length → io.article_len s i ⦃ r => match r with
    | .Ok n => n.val = (b.articles.map List.length)[i.val]!
    | .Err _ => True ⦄
  article : ∀ s (i : Usize), i.val < b.articles.length → Appends bytes s b.articles[i.val]! (io.article s i)
  overflow : ∀ s flag, io.overflow s flag ⦃ _ => True ⦄

private def observe (bytes : O → Stream) (s : stream.Writer O) : Writer :=
  ⟨bytes s.out, s.offset.val, s.arena.val, s.norms.val.flatMap fun a => a.val⟩

private theorem narrow_self (ty : UScalarTy) (x : UScalar ty) : narrow ty x.val = x := by
  rw [UScalar.eq_equiv_bv_eq, BitVec.toNat_eq]
  exact narrow_val ty _ x.bv.isLt

local macro "append_step" spec:term : tactic => `(tactic| (
  refine WP.spec_bind $spec ?_
  rintro ⟨res,out⟩ h
  cases res <;> simp [Emitted, observe, action, put] at h ⊢
  exact h))

set_option maxHeartbeats 1200000 in
private theorem callback {io : Output O T E} {bytes v b row} (a : Adapter io bytes v b row) :
    Sink (stream.Writer.Insts.StreamEmit io) (observe bytes) b (action v b row) := by
  intro w p valid
  simp only [stream.Writer.Insts.StreamEmit.emit]
  cases p with
  | Header => append_step (a.header w.out)
  | Padding => append_step (a.padding w.out)
  | Centers => append_step (a.centers w.out)
  | Books => append_step (a.books w.out)
  | Norms =>
    have ns := a.norms w.out w.norms.deref
    simp only [alloc.vec.Vec.deref, Slice.from_val] at ns
    simp only [alloc.vec.Vec.deref]
    append_step ns
  | ClusterZero =>
    simp only [lift,bind_ok,action,v.wordLayout]
    append_step (a.raw w.out _)
  | OffsetZero =>
    simp only [lift,bind_ok,action,v.wideLayout]
    append_step (a.raw w.out _)
  | Row col x =>
    cases col with
    | Code => append_step (a.code w.out x)
    | Passage => append_step (a.passage w.out x)
    | Vector =>
      simp only [lift,bind_ok]
      split
      · refine WP.spec_bind (a.overflow _ _) ?_
        simp [Emitted]
      · have bound : w.norms.val.length < Usize.max := by scalar_tac
        refine WP.spec_bind (a.vector w.out x) ?_
        rintro ⟨res,out⟩ h
        cases res with
        | Err _ => step*; simp_all [Emitted]
        | Ok n =>
          obtain ⟨written,norm⟩ := h
          step as ⟨cf,hcf⟩
          rw [hcf]
          dsimp only [lift,bind_ok]
          refine WP.spec_bind (alloc.vec.Vec.push_spec _ _ bound) ?_
          intro buf hb
          simp [Emitted,observe,action,vector,v.wordLayout,written,norm,hb]
  | Indexed field i =>
    cases field with
    | Article =>
      change i.val < b.articles.length at valid
      have len : i.val < (b.articles.map put).length := by simpa using valid
      simp only [action,getElem!_pos (b.articles.map put) i.val len,List.getElem_map]
      have h := a.article w.out i valid
      rw [getElem!_pos b.articles i.val valid] at h
      append_step h
    | CenterNorm =>
      change i.val < b.clusters.length at valid
      refine WP.spec_bind (a.center w.out i valid) ?_
      intro n eq
      have len : i.val < (b.clusters.map (put ∘ v.word.encode ∘ Catalog.Cluster.norm)).length := by simpa using valid
      simp only [bind_ok,lift,action]
      rw [getElem!_pos (b.clusters.map (put ∘ v.word.encode ∘ Catalog.Cluster.norm)) i.val len,
        List.getElem_map]
      simp only [Function.comp_def,v.wordLayout]
      rw [getElem!_pos (b.clusters.map Catalog.Cluster.norm) i.val (by simpa using valid),List.getElem_map] at eq
      subst n
      append_step (a.raw w.out _)
    | ClusterEnd =>
      change i.val < b.clusters.length at valid
      refine WP.spec_bind (a.cluster w.out i valid) ?_
      intro res h
      cases res with
      | Err _ => step*; simp_all [Emitted]
      | Ok n =>
        change n.val = (sizes b.clusters)[i.val]! at h
        have check := U32.checked_add_bv_spec w.offset n
        simp only [core.result.Result.Insts.CoreOpsTry.branch,bind_ok,lift]
        cases eq : w.offset.checked_add n with
        | none => refine WP.spec_bind (a.overflow _ _) ?_; simp [Emitted]
        | some stop =>
          rw [eq] at check
          refine WP.spec_bind (a.raw w.out _) ?_
          rintro ⟨r,out⟩ hr
          cases r with
          | Err _ => simp [Emitted]
          | Ok _ =>
            simp only [WP.uncurry'_pair,Std.Array.to_slice] at hr
            have size : i.val < (sizes b.clusters).length := by simpa [sizes] using valid
            rw [getElem!_pos (sizes b.clusters) i.val size] at h
            have len : i.val < ((sizes b.clusters).map (clusterEnd v)).length := by simpa using size
            simp [Emitted,observe,action,getElem!_pos ((sizes b.clusters).map (clusterEnd v)) i.val len,
              clusterEnd,← h,← check.2.1,narrow_self,v.wordLayout,hr]
    | ArticleEnd =>
      change i.val < b.articles.length at valid
      refine WP.spec_bind (a.length w.out i valid) ?_
      intro res h
      cases res with
      | Err _ => step*; simp_all [Emitted]
      | Ok n =>
        change n.val = (b.articles.map List.length)[i.val]! at h
        have check := U64.checked_add_bv_spec w.arena n
        simp only [core.result.Result.Insts.CoreOpsTry.branch,bind_ok,lift]
        cases eq : w.arena.checked_add n with
        | none => refine WP.spec_bind (a.overflow _ _) ?_; simp [Emitted]
        | some stop =>
          rw [eq] at check
          refine WP.spec_bind (a.raw w.out _) ?_
          rintro ⟨r,out⟩ hr
          cases r with
          | Err _ => simp [Emitted]
          | Ok _ =>
            simp only [WP.uncurry'_pair,Std.Array.to_slice] at hr
            rw [getElem!_pos (b.articles.map List.length) i.val (by simpa using valid),List.getElem_map] at h
            have len : i.val < ((b.articles.map List.length).map (articleEnd v)).length := by simpa using valid
            simp only [action]
            rw [getElem!_pos ((b.articles.map List.length).map (articleEnd v)) i.val len,
              List.getElem_map,List.getElem_map]
            simp [Emitted,observe,articleEnd,← h,← check.2.1,narrow_self,v.wideLayout,hr]

theorem rust_write {io : Output O T E} {bytes : O → Stream} (v : Views) (b : Catalog.Bundle)
    (gs : Groups T) (docs : U32) (row : T → Catalog.Row) (source : Source b gs docs row)
    (a : Adapter io bytes v b row) (s : O) (empty : bytes s = []) (cap : Usize) :
    stream.serialize io gs docs s cap ⦃ r => match r with
      | .Ok out => bytes out = encode v b
      | .Err _ => True ⦄ := by
  unfold stream.serialize
  refine WP.spec_bind (traversal v b gs docs row source (callback a) _ ?_) ?_
  · simp [observe,empty,alloc.vec.Vec.with_capacity,alloc.vec.Vec.new]
  rintro ⟨r,out⟩ h
  cases r <;> step*
  simp_all [observe]

#print axioms rust_write
end Omnipotent.V2
