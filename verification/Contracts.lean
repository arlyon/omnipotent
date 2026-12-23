import Execution
import Lean

open Lean

-- Use the elaborated declarations, not a source regex: implicit arguments,
-- typeclass binders, definitions and inductive constructors all matter.
-- Do not traverse proof terms or the implementation under verification.
private partial def contract (env : Environment) (n : Name) (seen : NameSet) : IO NameSet := do
  if seen.contains n then return seen
  let some info := env.find? n | throw <| IO.userError s!"missing contract {n}"
  let mut seen := seen.insert n
  let mut deps := info.type.getUsedConstants
  let mut text := reprStr info.type
  match info with
  | .defnInfo d =>
    text := text ++ "\n" ++ reprStr d.value
    deps := deps ++ d.value.getUsedConstants
  | .inductInfo i => deps := deps ++ i.ctors.toArray
  | _ => pure ()
  IO.FS.writeFile ("contracts/" ++ n.toString) text
  for dep in deps do
    if (`Omnipotent).isPrefixOf (privateToUserName dep) then
      seen ← contract env dep seen
  return seen

run_cmd do
  let env ← getEnv
  let mut seen : NameSet := {}
  for line in (← IO.FS.lines "audited.txt") do
    seen ← contract env ("Omnipotent." ++ line).toName seen
