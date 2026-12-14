export const calls:string[]=[]
export const source="红石钟.litematic"
const file={folder:source,bytes:1100,modified:1700000000000}
const files=[file,{...file,folder:"b".repeat(180)+".litematic"}]
const preview={info:{name:source,version:"格式 v7",played:0},target:"副本.litematic",total:1100,files:1,available:1024**3,packs:false}
export async function invoke(cmd:string,args:Record<string,unknown>={}){
  calls.push(cmd)
  const {id,key,hash,ticket}=args
  if(id==="dest"&&cmd==="copy_world"&&ticket==="cross")return
  if(id!=="src")throw Error("wrong profile "+cmd)
  if(cmd==="list_schematics")return {files:[...files],skipped:0}
  if(cmd==="plan_world_copy"&&args.action==="schematic")return {...preview,ticket:"import"}
  if(cmd==="copy_world"&&ticket==="import"){
    files.push({...file,folder:preview.target})
    return
  }
  if(key!==source)throw Error("wrong file "+cmd)
  if(cmd==="describe_schematic")return {version:7,regions:2,size:[50,12,23],count:5,blocks:[["minecraft:stone",3],["minecraft:redstone_wire",2]],hash:"sample",duplicates:["相同.litematic"]}
  if(hash!=="sample")throw Error("wrong hash "+cmd)
  if(cmd==="plan_schematic_copy"&&args.target==="dest")return {...preview,ticket:"cross"}
  if(cmd==="export_schematic"&&args.confirmed)return "exports/RedTick-demo.litematic"
  throw Error("unexpected "+cmd)
}
