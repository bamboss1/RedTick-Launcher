const roleKey="rt.singleplayer.name.v1"
export const nameHint="角色名需为 3–16 个英文字母、数字或下划线。"
export function validRole(name:unknown):name is string {
  return typeof name==="string"&&/^[A-Za-z0-9_]{3,16}$/.test(name)
}
export function readSetting(key:string){
  try{return localStorage.getItem(key)}catch{return null}
}
export function readRole(){
  const name=readSetting(roleKey)
  return validRole(name)?name:"Player"
}
export function rememberRole(name:string){
  if(!validRole(name))return
  try{localStorage.setItem(roleKey,name)}catch{/* Private sessions can still use a local role. */}
}

const rolesKey="rt.singleplayer.roles.v1"
export function localRoles():string[]{
  try{
    const list:unknown=JSON.parse(readSetting(rolesKey)??"[]")
    if(Array.isArray(list))return Array.from(new Set(list.filter(validRole))).slice(0,8)
  }catch{/* Ignore invalid legacy values. */}
  return []
}
// Commit only complete edits. Never turn each intermediate keystroke into a role.
export function saveRoles(list:string[],name:string,remove=false){
  if(!validRole(name))return list
  const rest=list.filter(value=>value!==name)
  const next=(remove?rest:[name,...rest]).slice(0,8)
  try{localStorage.setItem(rolesKey,JSON.stringify(next))}catch{/* Keep this session usable. */}
  return next
}
