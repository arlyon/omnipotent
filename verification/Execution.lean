import Routing
import Write
open Aeneas Aeneas.Std Result omnipotent_index omnipotent_index.search
namespace Omnipotent.Execution
open Catalog Routing Shortlist

-- A successful writer for one slot. No postcondition on the file is assumed.
def Written (v : V2.Views) (b : Bundle) (file : V2.Stream) :=
  ∃ (O T E : Type) (io : stream.Output O T E) (bytes : O → V2.Stream) (gs : V2.Groups T)
    (docs : U32) (row : T → Row) (s out : O) (cap : Usize), V2.Source b gs docs row ∧
    V2.Adapter io bytes v b row ∧ bytes s = [] ∧
    stream.serialize io gs docs s cap = ok (.Ok out) ∧ bytes out = file

-- Both readers consume the actual output of the extracted traversal. A full
-- borrow requires a representable slice; a directory needs only the prefix.
def Parsed (b : Bundle) (file : V2.Stream) (ram : Nat) :=
  (∀ input : Slice U8, input.val = file.take ram →
    omnipotent_format.bundle.Directory.parse input ⦃ r => match r with
      | .Ok d => V2.DirMatches d b | .Err _ => False ⦄) ∧
  (∀ input : Slice U8, input.val = file →
    omnipotent_format.bundle.Bundle.parse input ⦃ r => match r with
      | .Ok d => V2.Matches d b | .Err _ => False ⦄)

theorem roundtrip {v b file ram} (valid : V2.Valid b) (run : Written v b file)
    (fits : (V2.directory v b).length ≤ ram) :
    V2.represents v file b ∧ file = V2.encode v b ∧ Parsed b file ram := by
  obtain ⟨O,T,E,io,bytes,gs,docs,row,s,out,cap,src,adapter,empty,run,rfl⟩ := run
  have h := V2.rust_write v b gs docs row src adapter s empty cap
  rw [run, WP.spec_ok] at h
  rw [show bytes out = V2.encode v b from h]
  refine ⟨V2.roundtrip v b valid, rfl, ?_, ?_⟩
  · intro input eq
    unfold V2.encode at eq
    rw [List.take_append, List.take_of_length_le fits] at eq
    exact V2.rust_directory v b valid input _ eq
  · intro input eq
    refine WP.spec_mono (V2.rust_parse v input) ?_
    intro r parsed
    cases r with
    | Err _ => exact parsed b valid eq
    | Ok _ =>
      obtain ⟨other,hv,bytes,fields⟩ := parsed
      rw [V2.unique v b other valid hv (eq.symm.trans bytes)]
      exact fields

def Mounted (v : V2.Views) (card : Snapshot) (lib : Library) (ram : Nat → Nat) :=
  Represents (V2.represents v) card lib ∧ ∀ i b, lib[i]? = some (some b) →
    card.bytes i = V2.encode v b ∧ Parsed b (card.bytes i) (ram i)

abbrev Id := Nat × Nat

def address (k : RankKey) : Id := ((ofLex (ofLex k).2).1, (ofLex (ofLex (ofLex k).2).2).1)

-- The heap supplies only a key. Read the center from the corresponding slot
-- and the adjacent offsets and norm from its parsed prefix.
def SpanRun (v : V2.Views) (card : Snapshot) (ram : Nat → Nat) (q : Query) (k : RankKey) (s : Span) :=
  ∃ (input : Slice U8) (d : omnipotent_format.bundle.Directory) (slot : U16) (id first stop norm : U32)
    (b : Bundle) (c : Cluster) (proj : I32) (r : Rank) (bias : I64),
    (slot.val,id.val) = address k ∧ input.val = (card.bytes slot.val).take (ram slot.val) ∧
    omnipotent_format.bundle.Directory.parse input = ok (.Ok d) ∧
    V2.decode v (card.bytes slot.val) = some b ∧ b.clusters[id.val]? = some c ∧
    d.clusters.val[id.val]? = some first ∧ d.clusters.val[id.val+1]? = some stop ∧
    d.center_norms.val[id.val]? = some norm ∧ omnipotent_format.bundle.dot q c.center = ok proj ∧
    routing_rank slot id proj norm true = ok r ∧ d.header.bias r.projection = ok bias ∧
    leaf_span r first stop bias = ok s

-- Only the keys left in the Rust buffer reach the child scan. No logical
-- root objects or selected-set equality are supplied by the caller.
def RootRun (lib : Library) (q : Query) (p : Limits) (keys : List RankKey) :=
  ∃ (S B : Type) (src : RootSource S) (buf : RootBuffer B) (s : S) (w out : B)
    (slots k : Usize) (buffer : Routing.Buffer buf), RootAccess src s lib q ∧
    slots.val = lib.length ∧ lib.length ≤ 32 ∧ k.val = p.roots ∧
    search.select_roots src buf s slots k w = ok out ∧ buffer.keys out = keys

def childrenAt (v : V2.Views) (card : Snapshot) (k : RankKey) : List Leaf :=
  let (slot,id) := address k
  match V2.decode v (card.bytes slot) with
  | none => []
  | some b => children ⟨slot,b,id,(b.clusters.drop (8*id)).take 8⟩

private theorem route_keys {v card ram lib q p keys} (mounted : Mounted v card lib ram)
    (run : RootRun lib q p keys) :
    (((keys.flatMap (childrenAt v card)).map (leafKey q)).foldl (offer p.leaves) []) =
      (route lib q p).map (leafKey q) := by
  obtain ⟨S,B,src,buf,s,w,out,slots,k,buffer,access,size,limit,budget,exec,rfl⟩ := run
  have selected := Routing.select_roots access buffer w slots k p size limit budget
    (fun i b h => (V2.decode_sound v _ _ (mounted.1.contents i b h)).1)
  rw [exec,WP.spec_ok] at selected
  have same : ((chosenRoots lib q p).map (rootKey q)).flatMap (childrenAt v card) =
      (chosenRoots lib q p).flatMap children := by
    rw [List.flatMap_def,List.flatMap_def,List.map_map]
    apply congrArg List.flatten
    apply List.map_congr_left
    intro r hr
    obtain ⟨present,group⟩ := root_provenance lib q p r hr
    have decoded : V2.decode v (card.bytes r.slot) = some r.bundle := mounted.1.contents _ _ present
    have addr : address (rootKey q r) = (r.slot,r.id) := rfl
    simp only [Function.comp_apply,childrenAt,addr,decoded,← group]
  have perm := selected.flatMap_right (childrenAt v card)
  rw [same] at perm
  unfold route
  rw [select_keys, ← Shortlist.permuted p.leaves (perm.map _)]
  simpa [show top (α := RankKey) p.leaves [] = [] by simp [top]] using
    Shortlist.scan p.leaves ([] : List RankKey) (((buffer.keys out).flatMap (childrenAt v card)).map (leafKey q))

def Routed (v : V2.Views) (card : Snapshot) (ram : Nat → Nat) (lib : Library) (q : Query) (p : Limits)
    (jobs : List Storage.Job) :=
  ∃ roots requested trimmed physical left base,
    RootRun lib q p roots ∧
    List.Forall₂ (SpanRun v card ram q)
      (((roots.flatMap (childrenAt v card)).map (leafKey q)).foldl (offer p.leaves) []) requested ∧
    (left : U64).val = p.scanBytes / 32 ∧ Storage.budget requested left = ok trimmed ∧
    physical.Perm trimmed ∧ Storage.Scan base physical jobs

private theorem span_pairs {v card lib ram q p ss} (mounted : Mounted v card lib ram)
    (runs : List.Forall₂ (SpanRun v card ram q) ((route lib q p).map (leafKey q)) ss) :
    List.Forall₂ (SpanOf q) (route lib q p) ss := by
  rw [List.forall₂_map_left_iff] at runs
  generalize heq : route lib q p = ls at runs ⊢
  have selected : ∀ l ∈ ls, l ∈ route lib q p := by rw [heq]; exact fun _ h => h
  clear heq
  induction runs with
  | nil => exact .nil
  | @cons l s ls rest run _ ih =>
    obtain ⟨hl,tail⟩ := List.forall_mem_cons.mp selected
    refine .cons ?_ (ih tail)
    obtain ⟨input,d,slot,id,first,stop,norm,b,c,proj,r,bias,addr,bytes,parse,read,atId,a,z,n,dot,rank,shift,span⟩ := run
    obtain ⟨present,cluster,_⟩ := Routing.provenance lib q p l hl
    change (slot.val,id.val) = (l.slot,l.id) at addr
    obtain ⟨hs,hi⟩ := Prod.mk.inj addr
    rw [hs] at bytes read
    have decoded : V2.decode v (card.bytes l.slot) = some l.bundle := mounted.1.contents _ _ present
    rw [decoded] at read
    cases Option.some.inj read
    rw [hi,cluster] at atId
    cases Option.some.inj atId
    have valid := V2.decode_sound v _ _ decoded
    have parsed := (mounted.2 _ _ present).2.1 input bytes
    rw [parse, WP.spec_ok] at parsed
    obtain ⟨header,table,norms,_⟩ := (show V2.DirMatches d l.bundle from parsed)
    obtain ⟨small,start,finish⟩ := selected_pair lib q p l hl valid
    have values : d.clusters.val.map UScalar.val = 0 :: V2.ends 0 (V2.sizes l.bundle.clusters) := by
      rw [table,List.map_cons,V2.offsets_id .U32 _ _ (by rw [Nat.zero_add]; exact valid.2.2.1)]
      rfl
    rw [← values, List.getElem?_map, ← hi, a] at start
    rw [← values, List.getElem?_map, ← hi, z] at finish
    rw [norms,hi,List.getElem?_map,cluster] at n
    rw [header] at shift
    rw [← Option.some.inj n] at rank
    have spec := span_spec q l slot id first stop hs hi small (Option.some.inj start) (Option.some.inj finish)
    rw [dot,WP.spec_ok,rank,WP.spec_ok] at spec
    have made := spec.2
    rw [shift,WP.spec_ok,span,WP.spec_ok] at made
    exact made

abbrev Rows := Id → Option (Leaf × Row)

-- One successful fixed-width read at an absolute byte address. The suffix
-- may include other columns; the prefix may span many physical extents.
def readAt {α : Type} (view : Wire.View α) (file : V2.Stream) (base width i : Nat) :=
  view.decode ((file.drop (base + width*i)).take width)

private theorem record_at {α : Type} (view : Wire.View α) (pre tail : V2.Stream)
    (xs : List α) (i : Nat) (x : α) (h : xs[i]? = some x) :
    readAt view (pre ++ (xs.flatMap view.encode ++ tail)) pre.length view.width i = some x := by
  obtain ⟨lt,eq⟩ := List.getElem?_eq_some_iff.mp h
  unfold readAt
  rw [← List.drop_drop,List.drop_left,← List.take_append_drop i xs,List.flatMap_append,
    List.drop_eq_getElem_cons lt,eq,List.flatMap_cons,List.append_assoc,List.append_assoc,
    List.drop_left' (by rw [V2.column_size,List.length_take,min_eq_left lt.le]),
    List.take_left' (view.size x)]
  exact (view.exactBytes _ x).mpr rfl

-- Only leaf membership and the unscored passage come from the logical
-- directory. Search values come from byte reads, not the decoded row.
def atOffsets (v : V2.Views) (file : V2.Stream) (base count i : Nat) (r : Row) : Option Row := do
  let code ← readAt v.code file base 32 i
  let vector ← readAt v.vector file (base + 32*count) 256 i
  let norm ← readAt v.word file (base + 32*count + 256*count) 4 i
  return {r with code,vector,norm}

theorem physical_row (v : V2.Views) (b : Bundle) (valid : V2.Valid b) (i : Nat) (r : Row)
    (present : (b.clusters.flatMap Cluster.rows)[i]? = some r) :
    atOffsets v (V2.encode v b) (Layout.dirSize (V2.header b) + 256*b.clusters.length + 65536)
      (V2.sizes b.clusters).sum i r = some r := by
  let rows := (b.clusters.map Cluster.rows).flatten
  have h : rows[i]? = some r := present
  have n : rows.length = (V2.sizes b.clusters).sum := List.length_flatten ..
  have size := (V2.directory_sound v _ _ _ (V2.directory_roundtrip v b valid [])).2.2.2.2
  simp only [List.append_nil,List.length_nil,Nat.add_zero] at size
  let pre := V2.directory v b ++ (b.clusters.map Cluster.center).flatMap v.vector.encode ++ v.book.encode b.books
  let codes := (rows.map Row.code).flatMap v.code.encode
  let vectors := (rows.map Row.vector).flatMap v.vector.encode
  have cw := V2.width_of v.code 32 (by intro x; rw [v.codeLayout]; simp)
  have vw := V2.width_of v.vector 256 (by intro x; rw [v.vectorLayout]; simp)
  have nw := V2.width_of v.word 4 (by intro x; rw [v.wordLayout]; simp)
  have book : (v.book.encode b.books).length = 65536 := by
    rw [v.bookLayout]
    simp only [List.length_flatMap,List.length_map,Std.Array.property,List.map_const',List.sum_replicate,smul_eq_mul]
    rfl
  have base : pre.length = Layout.dirSize (V2.header b) + 256*b.clusters.length + 65536 := by
    simp only [pre,List.length_append,V2.column_size,List.length_map,vw,size,book]
  let tail := (rows.map Row.passage).flatMap v.passage.encode ++
      ((0#u64 :: (V2.ends 0 (b.articles.map List.length)).map (V2.narrow .U64)).flatMap v.wide.encode ++ b.articles.flatten)
  have code := record_at v.code pre (vectors ++ ((rows.map Row.norm).flatMap v.word.encode ++ tail))
    (rows.map Row.code) i r.code (by simp [List.getElem?_map,h])
  have vec := record_at v.vector (pre ++ codes) ((rows.map Row.norm).flatMap v.word.encode ++ tail)
    (rows.map Row.vector) i r.vector (by simp [List.getElem?_map,h])
  have norm := record_at v.word (pre ++ codes ++ vectors) tail (rows.map Row.norm) i r.norm
    (by simp [List.getElem?_map,h])
  have file : V2.encode v b = pre ++ (codes ++ (vectors ++ ((rows.map Row.norm).flatMap v.word.encode ++ tail))) := by
    simp only [V2.encode,pre,codes,vectors,rows,tail,List.append_assoc]
  have lc : codes.length = 32 * (V2.sizes b.clusters).sum := by unfold codes; rw [V2.column_size,cw,List.length_map,n]
  have lv : vectors.length = 256 * (V2.sizes b.clusters).sum := by unfold vectors; rw [V2.column_size,vw,List.length_map,n]
  rw [base,cw] at code
  rw [List.length_append,base,lc,vw,List.append_assoc] at vec
  rw [List.length_append,List.length_append,base,lc,lv,nw,List.append_assoc,List.append_assoc] at norm
  unfold atOffsets
  rw [file,code,vec,norm]; rfl

def rowsAt (v : V2.Views) (card : Snapshot) (id : Id) : Option (Leaf × Row) := do
  let file := card.bytes id.1
  let b ← V2.decode v file
  let (l,r) ← (b.clusters.zipIdx.flatMap fun p =>
    p.1.rows.map fun r => (Leaf.mk id.1 b p.2 p.1, r))[id.2]?
  let actual ← atOffsets v file (Layout.dirSize (V2.header b) + 256*b.clusters.length + 65536)
    (V2.sizes b.clusters).sum id.2 r
  return (l,actual)

private theorem located {v card lib ram} (mounted : Mounted v card lib ram)
    (q : Query) (p : Limits) (l : Leaf) (hl : l ∈ route lib q p)
    (c : Candidate) (hc : c ∈ expand l) : rowsAt v card (identityOf c) = some (c.leaf,c.row) := by
  obtain ⟨present,cluster,_⟩ := Routing.provenance lib q p l hl
  have decoded : V2.decode v (card.bytes l.slot) = some l.bundle := mounted.1.contents _ _ present
  obtain ⟨⟨r,i⟩,hi,rfl⟩ := List.mem_map.mp hc
  obtain ⟨_,bound,atRow⟩ := List.mem_zipIdx hi
  simp only [Nat.sub_zero, Nat.zero_add] at atRow bound
  let cs := l.bundle.clusters.zipIdx
  let entries := fun x : Cluster × Nat => x.1.rows.map fun y => (Leaf.mk l.slot l.bundle x.2 x.1,y)
  have atCluster : cs[l.id]? = some (l.cluster,l.id) := by
    simp [cs, List.getElem?_zipIdx, cluster]
  obtain ⟨lt,eq⟩ := List.getElem?_eq_some_iff.mp atCluster
  have size : ((cs.take l.id).flatMap entries).length = firstRow l := by
    rw [List.length_flatMap]
    have fst : (cs.take l.id).map Prod.fst = l.bundle.clusters.take l.id := by
      rw [List.map_take, List.zipIdx_map_fst]
    unfold firstRow
    rw [← fst, List.map_map]
    simp [entries, Function.comp_def]
  have found : (cs.flatMap entries)[firstRow l + i]? = some (l,r) := by
    rw [← List.take_append_drop l.id cs,List.flatMap_append,List.getElem?_append_right (by omega),
      size,Nat.add_sub_cancel_left,List.drop_eq_getElem_cons lt,eq,List.flatMap_cons,
      List.getElem?_append_left (by simpa [entries] using bound)]
    simp [entries,List.getElem?_eq_getElem bound,← atRow]
  have flat : (cs.flatMap entries).map Prod.snd = l.bundle.clusters.flatMap Cluster.rows := by
    rw [List.map_flatMap,← List.zipIdx_map_fst 0 l.bundle.clusters,List.flatMap_map]
    simp [entries,cs,Function.comp_def]
  have row : (l.bundle.clusters.flatMap Cluster.rows)[firstRow l + i]? = some r := by
    rw [← flat,List.getElem?_map,found]; rfl
  have physical := physical_row v l.bundle (V2.decode_sound v _ _ decoded) _ _ row
  rw [← (mounted.2 _ _ present).1] at physical
  change rowsAt v card (l.slot,firstRow l + i) = some (l,r)
  unfold cs entries at found
  simp only [rowsAt,decoded,Bind.bind,Option.bind,found,physical]; rfl

def rankAt (q : Query) (data : Rows) (id : Id) : RankKey :=
  match data id with
  | some (l,r) => key (pqScore q l r.code) id.1 id.2
  | none => key 0 id.1 id.2 -- unreachable: each scanned code requires a successful lookup

variable {T : Type} {ops : MaxQueue T} {q : Query} {data : Rows} {heap : Page.Queue ops}

-- A page records calls, not postconditions on the scale, bias or LUT.
def Prepared (q : Query) (l : Leaf) (b : Batch) (lut : Table I8) :=
  ∃ init tmp raw scratch projection,
    omnipotent_format.bundle.prepare_lut q l.bundle.books init tmp = ok (raw,lut,scratch) ∧
    omnipotent_format.bundle.dot q l.cluster.center = ok projection ∧
    (V2.header l.bundle).bias projection = ok b.bias ∧ (V2.header l.bundle).step raw = ok b.step

def idsOf (jobs : List Storage.Job) := (Storage.seen jobs).map rowId

inductive Worker (heap : Page.Queue ops) (q : Query) (data : Rows) : List Storage.Job → T → Prop
  | start (s) (empty : heap.heap.rep s []) : Worker heap q data [] s
  | page {jobs s} (prev : Worker heap q data jobs s) (j : Storage.Job) (l : Leaf) (codes : Slice Code)
      (lut : Table I8) (out : T) (prep : Prepared q l j.batch lut) (slot : j.batch.slot.val = l.slot)
      (length : codes.length = j.count)
      (ordered : ∀ x ∈ idsOf jobs, x.1 < l.slot ∨ (x.1 = l.slot ∧ x.2 < j.batch.first.val))
      (source : ∀ x ∈ codes.val.zipIdx, ∃ r, data (l.slot,j.batch.first.val+x.2) = some (l,r) ∧ r.code = x.1)
      (run : scan_bounded ops s j.batch lut codes = ok out) :
      Worker heap q data (jobs ++ [j]) out

private theorem worker {jobs s} (w : Worker heap q data jobs s) (fits : Storage.Fits jobs) :
    heap.heap.rep s (top heap.limit.val ((idsOf jobs).map (rankAt q data))) ∧ ∀ x ∈ idsOf jobs,
      |(ofLex (rankAt q data x)).1| ≤ scoreLimit ∧ (ofLex (ofLex (rankAt q data x)).2).1 = x.1 ∧
      (ofLex (ofLex (ofLex (rankAt q data x)).2).2).1 = x.2 := by
  induction w with
  | start s empty => simpa [top,idsOf,Storage.seen] using empty
  | @page jobs s prev j l codes lut out prep slot length ordered source run ih =>
    specialize ih (fun x hx => fits x (List.mem_append_left _ hx))
    have fit : j.batch.first.val + codes.length ≤ 2^32 := by rw [length]; exact fits j (by simp)
    let b := j.batch
    have ids : idsOf (jobs ++ [j]) = idsOf jobs ++
        codes.val.zipIdx.map (fun x => (l.slot,b.first.val+x.2)) := by
      simp only [idsOf,Storage.seen,List.flatMap_append,List.flatMap_singleton,List.map_append]
      rw [Storage.Job.rows,← length]
      exact congrArg (_ ++ ·) (row_sequence l b.slot b.first.val codes.val slot)
    rw [ids]
    obtain ⟨init,tmp,raw,scratch,projection,table,dot,shift,step⟩ := prep
    have valid := prepare_lut_spec q l.bundle.books init tmp
    rw [table, WP.spec_ok] at valid
    have hd := dot_spec q l.cluster.center
    rw [dot, WP.spec_ok] at hd
    obtain ⟨hp,lo,hi⟩ := hd
    have bits (n : Fin 15) : (V2.narrow .U8 n.val).val = n.val := V2.narrow_val _ _ (by norm_num; omega)
    have center : (V2.header l.bundle).center_bits.val = l.bundle.centerBits.val := bits _
    have book : (V2.header l.bundle).book_bits.val = l.bundle.bookBits.val := bits _
    have bias := bias_spec (V2.header l.bundle) projection (by rw [center]; omega)
    have scale := step_spec (V2.header l.bundle) raw (by rw [book]; omega)
    rw [shift, WP.spec_ok, center, hp] at bias
    rw [step, WP.spec_ok, book] at scale
    have scores (x) (hx : x ∈ codes.val.zipIdx) : rankAt q data (l.slot,b.first.val+x.2) =
        key (pqScore q l x.1) l.slot (b.first.val+x.2) := by
      obtain ⟨r,read,code⟩ := source x hx
      simp [rankAt,b,read,code]
    have prior : Page.Prior b 0 ((idsOf jobs).map (rankAt q data)) := by
      intro k hk
      obtain ⟨x,hx,rfl⟩ := List.mem_map.mp hk
      obtain ⟨bound,a,d⟩ := ih.2 x hx
      exact ⟨bound, by rw [a,d,slot,Nat.add_zero]; exact ordered x hx⟩
    constructor
    · have h := Page.catalog_page heap.heap s _ q l b codes lut raw scratch valid slot bias scale ih.1 prior fit
      unfold scan_bounded at run
      rw [run, WP.spec_ok] at h
      simp only [List.map_append, List.map_map, Function.comp_def, List.map_congr_left scores]
      exact h
    intro x hx
    rcases List.mem_append.mp hx with old | new
    · exact ih.2 x old
    obtain ⟨⟨c,i⟩,hc,rfl⟩ := List.mem_map.mp new
    rw [scores _ hc, ← Page.catalog_key q l b lut raw scratch valid slot bias scale]
    have params : ValidParams b.bias.val b.step.val := by
      rw [bias, scale, ← hp]
      exact scaled_bounds _ _ _ _ (abs_le.mpr ⟨lo,hi⟩) valid.scale
    obtain ⟨sum,hs,small⟩ := WP.spec_exists (lookup_sum_spec lut c)
    obtain ⟨neg,eq,bound⟩ := WP.spec_exists (negative_score_spec b.bias b.step sum params small)
    rw [eq,hs] at bound
    exact ⟨bound,slot,rfl⟩

-- Drain one FIFO at a time in arbitrary merge order. Both sides of each
-- split are computed from the same dispatch log, preserving multiplicity.
inductive Merge (heap : Page.Queue ops) (q : Query) (data : Rows) : List Storage.Job → List RankKey → Prop
  | empty : Merge heap q data [] []
  | add {jobs : List Storage.Job} {held s} (i : Nat)
      (prev : Merge heap q data (jobs.filter fun j => !(j.worker == i)) held)
      (run : Worker heap q data (jobs.filter fun j => j.worker == i) s) :
      Merge heap q data jobs ((heap.items s).foldl (offer heap.limit.val) held)

private theorem merged {jobs held} (m : Merge heap q data jobs held) (fits : Storage.Fits jobs) :
    held = top heap.limit.val ((idsOf jobs).map (rankAt q data)) := by
  induction m with
  | empty => simp [top,idsOf,Storage.seen]
  | @add jobs held s i prev run ih =>
    have split := (List.perm_append_comm.trans (List.filter_append_perm (fun j => j.worker == i) jobs))
    have perm := ((split.flatMap_right Storage.Job.rows).map rowId).map (rankAt q data)
    have subset (p : Storage.Job → Bool) : Storage.Fits (jobs.filter p) :=
      fun j h => fits j (List.mem_filter.mp h).1
    have iter := (List.perm_insertionSort (· ≤ ·) (heap.items s)).symm
    rw [(worker run (subset _)).1.2.2] at iter
    rw [ih (subset _),worker_merge _ _ _ _ iter]
    apply Shortlist.permuted
    simpa only [List.flatMap_append,List.map_append,idsOf,Storage.seen] using perm

def rerank (q : Query) (physical : List Rerank.Row) :=
  let projections := physical.map fun r => (r, -dotPrefix q r.vector 256)
  top 10 (projections.map fun (r,p) =>
    toLex (p * r.norm.val, toLex (r.slot.val, toLex (r.id.val, (0 : Int)))))

-- Only retained rows are fetched. The device may return them in any order.
def Fetch (data : Rows) (k : RankKey) (r : Rerank.Row) :=
  (r.slot.val,r.id.val) = address k ∧
    (data (address k)).map (fun x => (x.2.vector,x.2.norm)) = some (r.vector,r.norm)

theorem end_to_end (v : V2.Views) (card : Snapshot) (lib : Library) (ram : Nat → Nat)
    (allocated : Allocated card) (tags : Compatible lib)
    (absent : ∀ i, lib[i]?.join = none → card.runs i = [])
    (stored : ∀ i b, lib[i]? = some (some b) → V2.Valid b ∧ Written v b (card.bytes i) ∧
      (V2.directory v b).length ≤ ram i)
    (p : Limits) (jobs : List Storage.Job) (held : List RankKey)
    (physical : List Rerank.Row) (routed : Routed v card ram lib q p jobs)
    (capacity : heap.limit.val = p.shortlist) (run : Merge heap q (rowsAt v card) jobs held)
    (reads : ∃ selected, physical.Perm selected ∧ List.Forall₂ (Fetch (rowsAt v card)) held selected) :
    Mounted v card lib ram ∧ rerank q physical = Catalog.search lib q p ∧
      (Storage.seen jobs).length * 32 ≤ p.scanBytes := by
  have parsed i b (present : lib[i]? = some (some b)) := by
    obtain ⟨valid,write,fits⟩ := stored i b present
    exact roundtrip valid write fits
  have mounted : Mounted v card lib ram :=
    ⟨⟨allocated,tags,fun i b h => (parsed i b h).1,absent⟩,fun i b h => (parsed i b h).2⟩
  obtain ⟨roots,req,trimmed,order,left,base,sorted,pairs,budget,trim,perm,scan⟩ := routed
  rw [route_keys mounted sorted] at pairs
  obtain ⟨cover,bound⟩ := route_coverage lib q p req trimmed order (span_pairs mounted pairs)
    left budget trim perm base jobs scan
  refine ⟨mounted,?_,bound⟩
  let requested := budgeted p.scanBytes ((route lib q p).map expand)
  have lookup (c : Candidate) (hc : c ∈ requested) : rowsAt v card (identityOf c) = some (c.leaf,c.row) := by
    obtain ⟨rs,hr,mem⟩ := List.mem_flatten.mp (List.mem_of_mem_take hc)
    obtain ⟨l,hl,rfl⟩ := List.mem_map.mp hr
    exact located mounted q p l hl c mem
  let pq := fun c : Candidate => key (pqScore q c.leaf c.row.code) c.leaf.slot c.id
  have kept : held = (shortlist lib q p).map pq := by
    rw [merged run (Storage.scan_spec scan).2,capacity,idsOf,
      permuted _ (cover.map (rankAt q (rowsAt v card))),List.map_map]
    unfold shortlist
    rw [select_keys]
    apply congrArg (top p.shortlist)
    apply List.map_congr_left
    intro c hc
    simp only [Function.comp_apply,rankAt,lookup c hc]; rfl
  obtain ⟨selected,order,fetch⟩ := reads
  rw [kept,List.forall₂_map_left_iff] at fetch
  refine (Rerank.two_pass q _ _ order).trans ?_
  unfold Catalog.search
  apply congrArg (top 10)
  have subset : ∀ c ∈ shortlist lib q p, c ∈ requested := fun _ hc =>
    (List.perm_insertionSort _ _).mem_iff.mp (List.mem_of_mem_take hc)
  clear kept order
  generalize shortlist lib q p = retained at subset fetch ⊢
  induction fetch with
  | nil => rfl
  | @cons c r cs rs pair tail ih =>
    obtain ⟨addr,fields⟩ := pair
    change (r.slot.val,r.id.val) = (c.leaf.slot,c.id) at addr
    change (rowsAt v card (identityOf c)).map _ = _ at fields
    rw [lookup c (subset c (by simp)), Option.map_some] at fields
    obtain ⟨a,d⟩ := Prod.mk.inj addr
    obtain ⟨vec,norm⟩ := Prod.mk.inj (Option.some.inj fields)
    rw [List.map_cons,List.map_cons,ih (fun x hx => subset x (by simp [hx]))]
    simp only [Rerank.key,Rerank.score,a,d,← vec,← norm,key]

#print axioms physical_row
#print axioms roundtrip
#print axioms end_to_end
end Omnipotent.Execution
