import Bundle
open Aeneas Aeneas.Std Result omnipotent_format
namespace Omnipotent.V2
open Wire

private theorem injective {α : Type} (v : View α) : Function.Injective v.encode := by
  intro x y equal
  have h := (v.exactBytes _ x).mpr rfl
  rw [equal, (v.exactBytes _ y).mpr rfl] at h
  exact (Option.some.inj h).symm

private theorem image {α : Type} {f : α → Stream} (inj : Function.Injective f)
    (x : α) (bs : Stream) (eq : bs = f x) : bundle.viewBytes f bs = ok (.Ok x) := by
  subst bs
  unfold bundle.viewBytes
  split
  · rename_i h; rw [inj h.choose_spec]
  · exact False.elim (by grind)

private theorem cast_column {α : Type} (v : View α) (bs : Slice U8) (xs : List α)
    (bytes : bs.val = xs.flatMap v.encode) :
    bundle.viewSlice v.encode bs ⦃ result => match result with
      | .Ok s => s.val = xs
      | .Err _ => False ⦄ := by
  have upper : xs.length ≤ Usize.max := by
    have h := bs.property
    rw [bytes, column_size] at h
    exact le_trans (Nat.le_mul_of_pos_left _ v.positive) h
  have inj : Function.Injective (fun s : Slice α => s.val.flatMap v.encode) := by
    intro a b eq
    change a.val.flatMap v.encode = b.val.flatMap v.encode at eq
    have len := congrArg List.length eq
    rw [column_size, column_size] at len
    have la := Nat.eq_of_mul_eq_mul_left v.positive len
    have ha := (many_spec v a.length (a.val.flatMap v.encode) a.val []).mpr ⟨rfl, by simp⟩
    have hb := (many_spec v a.length (a.val.flatMap v.encode) b.val []).mpr ⟨la.symm, by simpa using eq⟩
    rw [Slice.eq_iff]
    exact (Prod.mk.inj (Option.some.inj (ha.symm.trans hb))).1
  unfold bundle.viewSlice
  rw [image inj (Slice.from xs upper) _ (by simpa using bytes), WP.spec_ok]
  simp

private theorem table_end (empty : Bool) (base : Nat) (ns : List Nat)
    (pos : ∀ n ∈ ns, empty = true ∨ 0 < n) :
    bundle.lastBoundary empty base (ends base ns) = some (base + ns.sum) := by
  induction ns generalizing base with
  | nil => simp [bundle.lastBoundary, ends]
  | cons n ns ih =>
    obtain ⟨hn, rest⟩ := List.forall_mem_cons.mp pos
    rw [ends, bundle.lastBoundary, ite_eq_left (by grind), ih _ rest, List.sum_cons, Nat.add_assoc]

private theorem table_result {ty : UScalarTy} (empty : Bool) (xs : Slice (UScalar ty)) (ns : List Nat)
    (table : xs.val = (narrow ty 0 :: (ends 0 ns).map (narrow ty)))
    (fit : ns.sum < 2^ty.numBits) (pos : ∀ n ∈ ns, empty = true ∨ 0 < n) :
    bundle.tableEnd empty xs = ok (.Ok (narrow ty ns.sum)) := by
  have eq := offsets_id ty 0 ns (by simpa using fit)
  simp only [bundle.tableEnd, table, List.map_cons, eq, narrow_val ty 0 (by positivity),
    table_end empty 0 ns pos, Nat.zero_add]
  rfl

private theorem readHeader (v : Views) (b : Catalog.Bundle) (valid : Valid b) (input : Slice U8)
    (tail : Stream) (bytes : input.val = headerBytes (header b) ++ tail) :
    bundle.Header.parse input ⦃ r => r = .Ok (header b) ⦄ := by
  have eq : bundle.read_header input = ok (.Ok (header b)) := by
    unfold bundle.read_header
    apply image (show Function.Injective bundle.headerImage by
      change Function.Injective headerBytes; rw [← v.headerLayout]; exact injective v.header)
    rw [bytes, ← header_size (header b), List.take_left]; rfl
  unfold bundle.Header.parse
  rw [eq]
  simp only [bind_ok, core.result.Result.Insts.CoreOpsTry.branch]
  have h := header_roundtrip v.header v.headerLayout (header b) (header_fields b valid).1 tail
  unfold parseHeader at h
  rwa [(read_prefix v.header _ (header b) tail).mpr (by rw [v.headerLayout])] at h

private theorem split_at (bs : Slice U8) (w n : Usize) (chunk tail : Stream)
    (size : chunk.length = w.val * n.val) (bytes : bs.val = chunk ++ tail) :
    bundle.section bs w n ⦃ r => match r with
      | .Ok (x,y) => x.val = chunk ∧ y.val = tail
      | .Err _ => False ⦄ := by
  refine WP.spec_mono (section_spec bs w n) ?_
  intro r hr
  cases r with
  | Err e => cases e <;> simp [Slice.length, bytes, size] at hr
  | Ok p =>
    obtain ⟨x,y⟩ := p
    exact List.append_inj (hr.2.trans bytes) (hr.1.trans size.symm)

-- Consume a Rust `?` only after the called operation has proved success.
local macro "read_ok" spec:term "as" x:ident h:ident : tactic => `(tactic| (
  refine WP.spec_bind $spec ?_
  intro r hr
  rcases r with $x:ident | e
  case Err => contradiction
  have $h := hr
  clear hr
  simp only [bind_ok, core.result.Result.Insts.CoreOpsTry.branch]))

def DirMatches (d : bundle.Directory) (b : Catalog.Bundle) :=
  d.header = header b ∧ d.clusters.val = 0#u32 :: (ends 0 (sizes b.clusters)).map (narrow .U32) ∧
    d.center_norms.val = b.clusters.map Catalog.Cluster.norm ∧ d.rows.val = (sizes b.clusters).sum

theorem rust_directory (v : Views) (b : Catalog.Bundle) (valid : Valid b) (input : Slice U8)
    (tail : Stream) (bytes : input.val = directory v b ++ tail) :
    bundle.Directory.parse input ⦃ r => match r with
      | .Ok d => DirMatches d b
      | .Err _ => False ⦄ := by
  let ns := sizes b.clusters
  let table := 0#u32 :: (ends 0 ns).map (narrow .U32)
  let norms := b.clusters.map Catalog.Cluster.norm
  let pad := padding b.clusters.length
  have word : v.word.width = 4 := by
    have e := v.word.size 0#u32; rw [v.wordLayout] at e; exact e.symm.trans (by simp)
  have he : input.val = headerBytes (header b) ++ (table.flatMap v.word.encode ++
      (norms.flatMap v.word.encode ++ (pad ++ tail))) := by
    rw [bytes]; simp only [directory, List.append_assoc, table, norms, pad, ns]
  have size := input.property
  have len := congrArg List.length he
  rw [List.length_append, header_size] at len
  obtain ⟨_, hc, _⟩ := header_fields b valid
  unfold bundle.Directory.parse
  refine WP.spec_bind (readHeader v b valid input _ he) ?_
  rintro _ rfl
  simp only [bind_ok, core.result.Result.Insts.CoreOpsTry.branch, bundle.HEADER_BYTES]
  step as ⟨rest, drop, _⟩
  rw [he, show 32 = (headerBytes (header b)).length by rw [header_size],
    List.drop_left] at drop
  step as ⟨c,hc'⟩
  step as ⟨count, hcount⟩
  read_ok (split_at rest _ _ _ _ (by rw [column_size, word]; simp [table, ends_size, ns, sizes, hcount, hc', hc]) drop) as pair hp
  obtain ⟨t,r1⟩ := pair
  obtain ⟨ht,hr1⟩ := hp
  have words : bundle.read_words = bundle.viewSlice v.word.encode := by rw [show v.word.encode = _ from funext v.wordLayout]; rfl
  rw [words]
  read_ok (cast_column v.word t table ht) as clusters ht'
  have total := table_result true clusters ns ht' valid.2.2.1 (by simp)
  rw [bundle.row_count, total]
  simp only [bind_ok, lift]
  read_ok (split_at r1 _ _ _ _ (by rw [column_size, word]; simp [norms, hc', hc]) hr1) as pair hp
  obtain ⟨n,r2⟩ := pair
  obtain ⟨hn,hr2⟩ := hp
  read_ok (cast_column v.word n norms hn) as centers hn'
  step with Layout.padding_spec as ⟨p, hp, _⟩
  have plen : pad.length = p.val := by
    unfold Layout.dirSize at hp; rw [hc] at hp; simp [pad, padding]; omega
  read_ok (split_at r2 _ _ _ _ (by simp [plen]) hr2) as pair hpad
  obtain ⟨chunk,_⟩ := pair
  obtain ⟨eq,_⟩ := hpad
  have cast := UScalar.cast_val_mod_pow_greater_numBits_eq .Usize (narrow .U32 ns.sum)
    (by cases System.Platform.numBits_eq <;> simp [*])
  simp [bundle.zero_padding, eq, pad, padding, DirMatches, ht', hn', cast,
    narrow_val .U32 ns.sum valid.2.2.1, table, norms, ns]

def pass (p : Catalog.Passage) : package.PassageRef := ⟨p.article,p.node,p.start,p.stop⟩
private def unpack (p : package.PassageRef) : Catalog.Passage := ⟨p.resource,p.node,p.start,p.end⟩

private def passes (v : Views) : View package.PassageRef where
  width := v.passage.width
  positive := v.passage.positive
  encode p := v.passage.encode (unpack p)
  decode bytes := (v.passage.decode bytes).map pass
  size p := v.passage.size (unpack p)
  exactBytes bytes p := by
    constructor
    · intro h
      obtain ⟨x,hx,rfl⟩ := Option.map_eq_some_iff.mp h
      exact (v.passage.exactBytes bytes x).mp hx
    · intro h
      rw [(v.passage.exactBytes _ _).mpr h]; rfl
  total bytes h := by
    obtain ⟨x,hx⟩ := v.passage.total bytes h
    exact ⟨pass x, by rw [hx]; rfl⟩

def Matches (out : bundle.Bundle) (b : Catalog.Bundle) : Prop :=
  let rows := b.clusters.flatMap Catalog.Cluster.rows
  DirMatches out.directory b ∧ out.centroids.val = b.clusters.map Catalog.Cluster.center ∧
    out.codebooks = b.books ∧ out.codes.val = rows.map Catalog.Row.code ∧
    out.vectors.val = rows.map Catalog.Row.vector ∧ out.norms.val = rows.map Catalog.Row.norm ∧
    out.passages.val = (rows.map Catalog.Row.passage).map pass ∧
    out.article_offsets.val = 0#u64 :: (ends 0 (b.articles.map List.length)).map (narrow .U64) ∧
    out.articles.val = b.articles.flatten

private theorem offset_count (v : Views) (b : Catalog.Bundle) (input : Slice U8)
    (bytes : input.val = encode v b) : b.articles.length + 1 ≤ Usize.max := by
  have size := input.property
  have w : v.wide.width = 8 := by
    have eq := v.wide.size 0#u64; rw [v.wideLayout] at eq; exact eq.symm.trans (by simp)
  simp only [bytes, encode, List.length_append, column_size, List.length_map, List.length_cons,
    ends_size, w] at size
  omega

private theorem views (v : Views) :
    bundle.read_words = bundle.viewSlice v.word.encode ∧
    bundle.read_offsets = bundle.viewSlice v.wide.encode ∧
    bundle.read_vectors = bundle.viewSlice v.vector.encode ∧
    bundle.read_codes = bundle.viewSlice v.code.encode ∧
    bundle.read_passages = bundle.viewSlice (passes v).encode ∧
    ∀ bs, bundle.read_book bs = bundle.viewBytes v.book.encode bs.val := by
  have layout : (passes v).encode = fun p =>
      [p.resource,p.node,p.start,p.end].flatMap (fun x => (core.num.U32.to_le_bytes x).val) := by
    funext x; simp only [passes,unpack,v.passageLayout,v.wordLayout,List.flatMap_cons,List.flatMap_nil]
  rw [layout,funext v.wordLayout,funext v.wideLayout,funext v.vectorLayout,
    funext v.codeLayout,funext v.bookLayout]
  exact ⟨rfl,rfl,rfl,rfl,rfl,fun _ => rfl⟩

set_option maxHeartbeats 1500000 in
private theorem parse_encoded (v : Views) (b : Catalog.Bundle) (valid : Valid b) (input : Slice U8)
    (bytes : input.val = encode v b) :
    bundle.Bundle.parse input ⦃ result => match result with
      | .Ok out => Matches out b
      | .Err _ => False ⦄ := by
  have prefixEq : ∃ tail, input.val = directory v b ++ tail := by rw [bytes]; exact ⟨_, rfl⟩
  obtain ⟨tail, he⟩ := prefixEq
  have len := (directory_sound v _ _ _ (directory_roundtrip v b valid tail)).2.2.2.2
  rw [List.length_append] at len
  have dirLen : (directory v b).length = Layout.dirSize (header b) := Nat.add_right_cancel len
  obtain ⟨vh, hc, ha, _⟩ := header_fields b valid
  unfold bundle.Bundle.parse
  read_ok (rust_directory v b valid input tail he) as d hd
  have eh := hd.1
  rw [eh]
  step as ⟨na,hna⟩
  simp only [lift]
  step with Layout.directory_spec (header b) vh.2.1 as ⟨size, hs, _, _⟩
  have le : size.val ≤ input.length := by rw [hs, ← dirLen, Slice.length, he, List.length_append]; omega
  step as ⟨body, hb, _⟩
  step as ⟨c, hcount⟩
  have cast := UScalar.cast_val_mod_pow_greater_numBits_eq .Usize na
    (by cases System.Platform.numBits_eq <;> simp [*])
  have checked := Usize.checked_add_bv_spec (UScalar.cast .Usize na) 1#usize
  rw [ha] at hna
  cases add : Usize.checked_add (UScalar.cast .Usize na) 1#usize with
  | none =>
    rw [add] at checked
    simp only [cast, hna] at checked
    exact False.elim ((not_lt.mpr (offset_count v b input bytes)) checked)
  | some count =>
    rw [add] at checked
    have n : count.val = b.articles.length + 1 := by rw [checked.2.1,cast,hna]; rfl
    simp only [core.option.Option.ok_or, bind_ok]
    have payloadBytes : directory v b ++ body.val = encode v b := by
      rw [hb, hs, ← dirLen, he, List.drop_left, ← he, bytes]
    read_ok (rust_payload v b body c d.rows count (hcount.trans hc)
      (hd.2.2.2.trans (List.length_flatten ..).symm) n payloadBytes) as p hp
    obtain ⟨centers, book, codes, vectors, norms, refs, offsets, arena⟩ := hp
    obtain ⟨words,wide,vec,code,ref,bk⟩ := views v
    rw [words,wide,vec,code,ref,bk,image (injective v.book) _ _ book]
    read_ok (cast_column v.wide p.offsets _ offsets) as table htable
    let ns := b.articles.map List.length
    have sum : ns.sum = b.articles.flatten.length := (List.length_flatten ..).symm
    have finish := table_result false table ns htable (by rw [sum]; exact valid.2.2.2.1)
      (by simpa [ns] using valid.2.2.2.2)
    rw [bundle.arena_size, finish]
    simp only [bind_ok]
    have endEq : narrow .U64 ns.sum = UScalar.cast .U64 p.articles.len := by
      rw [UScalar.eq_equiv_bv_eq, BitVec.toNat_eq]
      change (narrow .U64 ns.sum).val = (UScalar.cast .U64 p.articles.len).val
      rw [sum, narrow_val .U64 _ valid.2.2.2.1, UScalar.cast_val_mod_pow_greater_numBits_eq,
        Slice.len_val, Slice.length, arena]
      cases System.Platform.numBits_eq <;> simp [*]
    rw [endEq]
    split
    · rename_i bad; simp at bad
    read_ok (cast_column v.vector p.centroids _ centers) as vs hvs
    read_ok (cast_column v.code p.codes _ codes) as cs hcs
    read_ok (cast_column v.vector p.vectors _ vectors) as xs hxs
    read_ok (cast_column v.word p.norms _ norms) as ns' hns
    read_ok (cast_column (passes v) p.passages (((b.clusters.flatMap Catalog.Cluster.rows).map
      Catalog.Row.passage).map pass) (by rw [List.flatMap_map]; exact refs)) as ps hps
    exact (WP.spec_ok _).mpr ⟨hd,hvs,rfl,hcs,hxs,hns,hps,htable,arena⟩

-- Reverse direction: do not assume any prefix, size, or writer provenance.
private theorem view_sound {α : Type} (f : α → Stream) (bs : Stream) :
    bundle.viewBytes f bs ⦃ r => match r with
      | .Ok x => bs = f x
      | .Err _ => True ⦄ := by
  unfold bundle.viewBytes
  split
  · rename_i h; exact (WP.spec_ok _).mpr h.choose_spec.symm
  · exact (WP.spec_ok _).mpr trivial

private theorem column_sound {α : Type} (v : View α) (bs : Slice U8) (n : Nat)
    (size : bs.length = v.width * n) :
    bundle.viewSlice v.encode bs ⦃ r => match r with
      | .Ok xs => xs.val.length = n ∧ bs.val = xs.val.flatMap v.encode
      | .Err _ => True ⦄ := by
  refine WP.spec_mono (view_sound (fun xs : Slice α => xs.val.flatMap v.encode) bs.val) ?_
  intro r h
  cases r with
  | Err _ => trivial
  | Ok xs =>
    refine ⟨Nat.eq_of_mul_eq_mul_left v.positive ?_,h⟩
    rw [← column_size, ← h]; exact size

private theorem boundary_sound {ty : UScalarTy} (empty : Bool) (base : Nat) (xs : List (UScalar ty))
    (fit : base < 2^ty.numBits) (last : Nat)
    (okEnd : bundle.lastBoundary empty base (xs.map UScalar.val) = some last) :
    last < 2^ty.numBits ∧ ∃ ns, xs = (ends base ns).map (narrow ty) ∧
      last = base + ns.sum ∧ ∀ n ∈ ns, empty = true ∨ 0 < n := by
  induction xs generalizing base with
  | nil => simp [bundle.lastBoundary] at okEnd; exact ⟨okEnd ▸ fit, [],rfl,by simp [okEnd],by simp⟩
  | cons x xs ih =>
    simp only [List.map_cons,bundle.lastBoundary] at okEnd
    split at okEnd <;> [skip; contradiction]
    rename_i inc
    obtain ⟨bound,ns,hx,hl,pos⟩ := ih x.val x.bv.isLt okEnd
    have same : narrow ty x.val = x := by
      rw [UScalar.eq_equiv_bv_eq,BitVec.toNat_eq]; exact narrow_val _ _ x.bv.isLt
    refine ⟨bound,(x.val-base) :: ns,?_,by rw [List.sum_cons]; omega,List.forall_mem_cons.mpr ⟨?_,pos⟩⟩
    · rw [ends,show base + (x.val-base) = x.val by omega,List.map_cons,same,hx]
    · grind

private theorem table_checked {ty : UScalarTy} (empty : Bool) (table : Slice (UScalar ty)) (n : Nat)
    (size : table.val.length = n+1) :
    bundle.tableEnd empty table ⦃ r => match r with
      | .Ok stop => ∃ ns, ns.length = n ∧ stop.val = ns.sum ∧
          table.val = narrow ty 0 :: (ends 0 ns).map (narrow ty) ∧ ∀ x ∈ ns, empty = true ∨ 0 < x
      | .Err _ => True ⦄ := by
  unfold bundle.tableEnd
  cases eq : table.val with
  | nil => simp [eq] at size
  | cons x xs =>
    simp only [List.map_cons]
    by_cases zero : x.val = 0
    · simp only [zero]
      cases last : bundle.lastBoundary empty 0 (xs.map UScalar.val) with
      | none => simp
      | some finish =>
        obtain ⟨fit,ns,hx,hl,pos⟩ := boundary_sound empty 0 xs (by positivity) _ last
        have he : x = narrow ty 0 := by
          rw [UScalar.eq_equiv_bv_eq,BitVec.toNat_eq]; exact zero.trans (narrow_val ty 0 (by positivity)).symm
        simp only [WP.spec_ok]
        refine ⟨ns,?_,(narrow_val ty finish fit).trans (by simpa using hl),by rw [he,hx],pos⟩
        simpa [eq,hx,ends_size] using size
    · cases h : x.val with
      | zero => contradiction
      | succ _ => exact (WP.spec_ok _).mpr trivial

-- Rust errors propagate; the soundness claim constrains every success.
local macro "accepted" spec:term "as" x:ident h:ident : tactic => `(tactic| (
  refine WP.spec_bind $spec ?_
  intro r hr
  rcases r with $x:ident | e
  case Err => simp [core.result.Result.Insts.CoreOpsTry.branch,
    core.result.Result.Insts.CoreOpsTry_traitFromResidualResult.from_residual, core.convert.FromSame]
  have $h := hr
  clear hr
  simp only [bind_ok, core.result.Result.Insts.CoreOpsTry.branch]))

private theorem checked_header (input : Slice U8) :
    bundle.Header.parse input ⦃ r => match r with
      | .Ok h => Layout.Valid h ∧ input.val = headerBytes h ++ input.val.drop 32
      | .Err _ => True ⦄ := by
  unfold bundle.Header.parse bundle.read_header
  accepted (view_sound bundle.headerImage _) as h eq
  refine WP.spec_mono (Layout.validate_spec h) ?_
  intro r hr
  cases r with
  | Err _ => trivial
  | Ok out =>
    obtain ⟨rfl,valid⟩ := hr
    exact ⟨valid,by change input.val.take 32 = headerBytes out at eq; rw [← eq,List.take_append_drop]⟩

def CheckedDirectory (v : Views) (input : Slice U8) (d : bundle.Directory) :=
  Layout.Valid d.header ∧ d.center_norms.val.length = Layout.clusters d.header ∧
  (∃ ns, ns.length = Layout.clusters d.header ∧ d.rows.val = ns.sum ∧
    d.clusters.val = 0#u32 :: (ends 0 ns).map (narrow .U32)) ∧
  d.rows.val < 2^32 ∧ Layout.dirSize d.header ≤ input.length ∧
  input.val = headerBytes d.header ++ (d.clusters.val.flatMap v.word.encode ++
    (d.center_norms.val.flatMap v.word.encode ++ (padding (Layout.clusters d.header) ++
      input.val.drop (Layout.dirSize d.header))))

set_option maxHeartbeats 1000000 in
theorem rust_directory_sound (v : Views) (input : Slice U8) :
    bundle.Directory.parse input ⦃ r => match r with
      | .Ok d => CheckedDirectory v input d
      | .Err _ => True ⦄ := by
  have word := width_of v.word 4 (by intro x; rw [v.wordLayout]; simp)
  have words : bundle.read_words = bundle.viewSlice v.word.encode := by rw [funext v.wordLayout]; rfl
  unfold bundle.Directory.parse
  accepted (checked_header input) as h hh
  obtain ⟨valid,head⟩ := hh
  have len := congrArg List.length head
  rw [List.length_append,header_size] at len
  have bound := valid.2.1
  simp only [bundle.HEADER_BYTES,words]
  step as ⟨rest,drop,_⟩
  step as ⟨c,hc⟩
  step as ⟨count,hcount⟩
  accepted (section_spec rest _ _) as pair hp
  obtain ⟨t,r1⟩ := pair
  obtain ⟨lt,ht⟩ := hp
  accepted (column_sound v.word t (Layout.clusters h + 1) (by rw [word,lt,hcount,hc]; rfl)) as table htable
  obtain ⟨size,bytes⟩ := htable
  unfold bundle.row_count
  accepted (table_checked true table _ size) as rows hr
  obtain ⟨ns,nslen,total,offsets,_⟩ := hr
  simp only [lift,bind_ok]
  accepted (section_spec r1 _ _) as pair hp
  obtain ⟨n,r2⟩ := pair
  obtain ⟨ln,hn⟩ := hp
  accepted (column_sound v.word n (Layout.clusters h) (by rw [word,ln,hc]; rfl)) as norms hnorms
  obtain ⟨nlen,nbytes⟩ := hnorms
  step with Layout.padding_spec as ⟨p,hp,_⟩
  accepted (section_spec r2 _ _) as pair hpad
  obtain ⟨pad,tail⟩ := pair
  obtain ⟨lp,ep⟩ := hpad
  simp [bundle.zero_padding]
  split
  · rename_i zero
    rw [WP.spec_ok]
    have same : pad.val = padding (Layout.clusters h) := by
      apply List.eq_replicate_iff.mpr
      constructor
      · simp [Slice.length] at lp
        unfold Layout.dirSize at hp; omega
      · exact zero
    have cast := UScalar.cast_val_mod_pow_greater_numBits_eq .Usize rows
      (by cases System.Platform.numBits_eq <;> simp [*])
    have all := head
    rw [← drop,← ht,← hn,← ep] at all
    have length : (headerBytes h ++ t.val ++ n.val ++ pad.val).length = Layout.dirSize h := by
      simp only [List.length_append,header_size]
      simp [Slice.length,hcount,hc] at lt ln lp
      omega
    have suffix : input.val.drop (Layout.dirSize h) = tail.val := by
      rw [all, ← length, ← List.append_assoc, ← List.append_assoc, ← List.append_assoc, List.drop_left]
    refine ⟨valid,nlen,⟨ns,nslen,cast.trans total,offsets⟩,cast ▸ rows.bv.isLt,?_,?_⟩
    · simp only [Slice.length,all,List.length_append] at *; omega
    · rw [suffix,← same,← nbytes,← bytes]; exact all
  · exact (WP.spec_ok _).mpr trivial

-- The reverse header direction also needs the inverse on raw byte arrays,
-- not just from_le_bytes (to_le_bytes n) = n.
private theorem le32 (a : Std.Array U8 4#usize) : core.num.U32.to_le_bytes (core.num.U32.from_le_bytes a) = a := by
  have cast {m n : Nat} (h : m = n) (x : BitVec m) : (x.cast h).toLEBytes = x.toLEBytes := by subst n; rfl
  have aux (a b c d : BitVec 8) : (BitVec.fromLEBytes [a,b,c,d]).toLEBytes = [a,b,c,d] := by
    simp [BitVec.fromLEBytes,BitVec.toLEBytes]
    refine ⟨?_,?_,?_⟩ <;> ext i hi <;> simp [BitVec.getElem_setWidth] <;> grind
  rw [Std.Array.eq_iff]
  simp only [core.num.U32.to_le_bytes,Std.Array.from_val,core.num.U32.from_le_bytes]
  change ((BitVec.fromLEBytes (a.val.map U8.bv)).cast (show _ = 32 by simp)).toLEBytes.map _ = a.val
  rw [cast]
  have four (xs : List U8) (h : xs.length = 4) :
      (BitVec.fromLEBytes (xs.map U8.bv)).toLEBytes.map (UScalar.mk (ty := .U8)) = xs := by
    rw [List.eq_getElem_of_length_eq_four xs h]
    exact congrArg (List.map (UScalar.mk (ty := .U8))) (aux _ _ _ _)
  exact four a.val a.property

private theorem header_inverse (h : bundle.Header) (valid : Layout.Valid h) (books : Books)
    (cs : List Catalog.Cluster) (articles : List Stream) (hc : cs.length = Layout.clusters h)
    (ha : articles.length = Layout.articles h) :
    ∃ b : Catalog.Bundle, header b = h ∧ b.clusters = cs ∧ b.articles = articles ∧ b.books = books := by
  obtain ⟨⟨magic,quant,width⟩,_,cx,bx,zero⟩ := valid
  refine ⟨⟨fun i => h.model.val[i.val]!, ⟨h.center_bits.val,by omega⟩,
    ⟨h.book_bits.val,by omega⟩, books,cs,articles⟩,?_,rfl,rfl,rfl⟩
  have model : Std.Array.make 8#usize (List.ofFn (fun i : Fin 8 => h.model.val[i.val]!)) (by simp) = h.model := by
    rw [Std.Array.eq_iff,Std.Array.make_val]
    apply List.ext_getElem (by simp)
    intro i _ hi
    rw [List.getElem_ofFn]; exact getElem!_pos _ i hi
  have same {ty} (x : UScalar ty) : narrow ty x.val = x := by
    rw [UScalar.eq_equiv_bv_eq,BitVec.toNat_eq]; exact narrow_val _ _ x.bv.isLt
  have hw : h.article_offset_bytes = 8#u8 := by scalar_tac
  have hz : h.reserved = 0#u8 := by scalar_tac
  -- Rewrite the whole magic before the reserved byte: both end in zero.
  simp only [header,hc,ha,Layout.clusters,Layout.articles,same,le32,model,bundle.MAGIC,
    ← magic,← quant,← hw]
  rw [← hz]

private theorem row_columns (cs : List Code) (vs : List Query) (ns : List U32) (ps : List Catalog.Passage)
    (hv : vs.length = cs.length) (hn : ns.length = cs.length) (hp : ps.length = cs.length) :
    let rs := splitRows cs vs ns ps
    rs.map Catalog.Row.code = cs ∧ rs.map Catalog.Row.vector = vs ∧ rs.map Catalog.Row.norm = ns ∧
      rs.map Catalog.Row.passage = ps := by
  induction cs generalizing vs ns ps with
  | nil => simp at hv hn hp; simp [hv,hn,hp,splitRows]
  | cons c cs ih =>
    cases vs <;> cases ns <;> cases ps <;> simp at hv hn hp
    simpa [splitRows] using ih _ _ _ hv hn hp

private theorem reconstruct (v : Views) (input : Slice U8) (d : bundle.Directory)
    (dir : CheckedDirectory v input d) (centers : List Query) (books : Books) (codes : List Code)
    (vectors : List Query) (norms : List U32) (refs : List Catalog.Passage) (ns : List Nat) (arena : Stream)
    (hc : centers.length = Layout.clusters d.header) (h1 : codes.length = d.rows.val)
    (h2 : vectors.length = d.rows.val) (h3 : norms.length = d.rows.val) (h4 : refs.length = d.rows.val)
    (ha : ns.length = Layout.articles d.header) (len : ns.sum = arena.length) (fit : arena.length < 2^64)
    (positive : ∀ n ∈ ns, 0 < n)
    (body : input.val.drop (Layout.dirSize d.header) = centers.flatMap v.vector.encode ++
      (v.book.encode books ++ (codes.flatMap v.code.encode ++ (vectors.flatMap v.vector.encode ++
      (norms.flatMap v.word.encode ++ (refs.flatMap v.passage.encode ++
      ((0#u64 :: (ends 0 ns).map (narrow .U64)).flatMap v.wide.encode ++ arena))))))) :
    ∃ b, Valid b ∧ input.val = encode v b := by
  obtain ⟨valid,nlen,⟨counts,n,total,table⟩,small,_,bytes⟩ := dir
  obtain ⟨ac,af⟩ := partition ns arena len
  have al := congrArg List.length ac
  rw [List.length_map,ha] at al
  let rows := splitRows codes vectors norms refs
  obtain ⟨rc,rv,rn,rp⟩ := row_columns codes vectors norms refs (h2.trans h1.symm) (h3.trans h1.symm) (h4.trans h1.symm)
  have rl : counts.sum = rows.length := by simp [rows,splitRows,h1,h2,h3,h4,total]
  obtain ⟨sizesC,flat⟩ := partition counts rows rl
  have cl := congrArg List.length sizesC
  rw [List.length_map,n] at cl
  obtain ⟨cc,cn,cr⟩ := rebuilt centers d.center_norms.val _ (hc.trans cl.symm) (nlen.trans cl.symm)
  have nc := congrArg List.length cr
  rw [List.length_map,cl] at nc
  obtain ⟨b,head,cs,ar,bk⟩ := header_inverse _ valid books _ _ nc al
  have sz : sizes b.clusters = counts := by rw [sizes,cs,cr,sizesC]
  refine ⟨b,⟨by rw [cs,nc]; exact valid.2.1,by rw [ar,al]; exact (core.num.U32.from_le_bytes d.header.articles).bv.isLt,
    by rw [sz,← total]; exact small,by rw [ar,af]; exact fit,?_⟩,?_⟩
  · rw [ar]
    intro a mem
    have mem' : a.length ∈ ns := ac ▸ List.mem_map_of_mem mem
    exact positive _ mem'
  · rw [body,table] at bytes
    unfold encode directory
    rw [head,sz,cs,ar,bk,cc,cn,cr,flat,ac,af,nc]
    simp only [rows,rc,rv,rn,rp,List.append_assoc]
    exact bytes

set_option maxHeartbeats 2000000 in
private theorem accepted_bytes (v : Views) (input : Slice U8) :
    bundle.Bundle.parse input ⦃ r => match r with
      | .Ok _ => ∃ b, Valid b ∧ input.val = encode v b
      | .Err _ => True ⦄ := by
  have word := width_of v.word 4 (by intro x; rw [v.wordLayout]; simp)
  have wide := width_of v.wide 8 (by intro x; rw [v.wideLayout]; simp)
  have code := width_of v.code 32 (by intro x; rw [v.codeLayout]; simp)
  have vec := width_of v.vector 256 (by intro x; rw [v.vectorLayout]; simp)
  have ref : (passes v).width = 16 := width_of v.passage 16
    (by intro x; rw [v.passageLayout,column_size,word]; rfl)
  obtain ⟨words,offsets,vectors,codes,passages,book⟩ := views v
  unfold bundle.Bundle.parse
  accepted (rust_directory_sound v input) as d dir
  change CheckedDirectory v input d at dir
  step as ⟨na,hna⟩
  simp only [lift]
  step with Layout.directory_spec d.header dir.1.2.1 as ⟨size,hs,_,_⟩
  have le : size.val ≤ input.length := hs ▸ dir.2.2.2.2.1
  step as ⟨body,hb,_⟩
  step as ⟨c,hc⟩
  have cast := UScalar.cast_val_mod_pow_greater_numBits_eq .Usize na
    (by cases System.Platform.numBits_eq <;> simp [*])
  have checked := Usize.checked_add_bv_spec (UScalar.cast .Usize na) 1#usize
  cases add : Usize.checked_add (UScalar.cast .Usize na) 1#usize with
  | none =>
    simp [core.option.Option.ok_or,core.result.Result.Insts.CoreOpsTry_traitFromResidualResult.from_residual]
  | some count =>
    rw [add] at checked
    have n : count.val = Layout.articles d.header + 1 := by rw [checked.2.1,cast,hna]; rfl
    simp only [core.option.Option.ok_or,bind_ok]
    accepted (payload_spec body c d.rows count) as p hp
    obtain ⟨l1,_,l2,l3,l4,l5,l6,all⟩ := hp
    rw [offsets,vectors,codes,words,passages,book]
    accepted (column_sound v.wide p.offsets (Layout.articles d.header + 1) (by rw [wide,l6,n])) as table ht
    obtain ⟨sizeTable,tableBytes⟩ := ht
    unfold bundle.arena_size
    accepted (table_checked false table _ sizeTable) as stop he
    obtain ⟨ns,naLen,total,endsEq,positive⟩ := he
    split
    · exact (WP.spec_ok _).mpr trivial
    rename_i endEq
    have len : ns.sum = p.articles.val.length := by rw [← total]; simpa using endEq
    have fit : p.articles.val.length < 2^64 := by rw [← len,← total]; exact stop.bv.isLt
    accepted (column_sound v.vector p.centroids (Layout.clusters d.header) (by rw [vec,l1,hc])) as vs hv
    accepted (view_sound v.book.encode p.books.val) as bk hbk
    accepted (column_sound v.code p.codes d.rows.val (by rw [code,l2])) as cs hcs
    accepted (column_sound v.vector p.vectors d.rows.val (by rw [vec,l3])) as xs hxs
    accepted (column_sound v.word p.norms d.rows.val (by rw [word,l4])) as norms hn
    accepted (column_sound (passes v) p.passages d.rows.val (by rw [ref,l5])) as ps hps
    refine (WP.spec_ok _).mpr (reconstruct v input d dir vs.val bk cs.val xs.val norms.val
      (ps.val.map unpack) ns p.articles.val hv.1 hcs.1 hxs.1 hn.1
      (by rw [List.length_map]; exact hps.1) naLen len fit (by simpa using positive) ?_)
    rw [hb,hs,hv.2,hbk,hcs.2,hxs.2,hn.2,hps.2,tableBytes,endsEq] at all
    rw [List.flatMap_map]; exact all.symm

-- A representable slice is accepted exactly when it is a canonical encoding.
-- Determinism lets the forward proof recover all returned fields, not just
-- the existence of some logical interpretation of the input bytes.
theorem rust_parse (v : Views) (input : Slice U8) :
    bundle.Bundle.parse input ⦃ r => match r with
      | .Ok out => ∃ b, Valid b ∧ input.val = encode v b ∧ Matches out b
      | .Err _ => ∀ b, Valid b → input.val ≠ encode v b ⦄ := by
  by_cases enc : ∃ b, Valid b ∧ input.val = encode v b
  · obtain ⟨b,valid,bytes⟩ := enc
    refine WP.spec_mono (parse_encoded v b valid input bytes) ?_
    intro r h
    cases r with
    | Ok _ => exact ⟨b,valid,bytes,h⟩
    | Err _ => contradiction
  · refine WP.spec_mono (accepted_bytes v input) ?_
    intro r h
    cases r with
    | Ok _ => exact False.elim (enc h)
    | Err _ => exact fun b valid bytes => enc ⟨b,valid,bytes⟩

#print axioms rust_directory_sound
#print axioms rust_parse
#print axioms rust_directory
end Omnipotent.V2
