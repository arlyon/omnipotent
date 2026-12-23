module
-- Share the positive-divisor div_euclid contract with the format kernels.
public import OmnipotentFormat.FunsExternal
@[expose] public section
open Aeneas Aeneas.Std Result

def core.num.I64.trailing_zeros (x : Std.I64) : Result Std.U32 :=
  ok ⟨BitVec.ofNat 32 x.bv.ctz.toNat⟩
