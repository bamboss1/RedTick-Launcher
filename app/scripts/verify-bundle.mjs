// Verify the expected default texture before Cargo embeds the frontend.
import {createHash} from "node:crypto"
import {readFileSync, readdirSync, existsSync} from "node:fs"
import {join} from "node:path"
const png=existsSync("src/steve.png")?readFileSync("src/steve.png"):null
const files=readdirSync("dist",{recursive:true,withFileTypes:true}).filter(f=>f.isFile())
if(!png||createHash("sha256").update(png).digest("hex")!=="c6f421ea9bda4c88dba601640bf8070df45ad4eb91ef74e3d49d38c15c6acf32")throw Error("Unexpected default skin")
let skin=false, size=0
for(const f of files){
  const bytes=readFileSync(join(f.parentPath,f.name))
  const code=bytes.toString()
  size+=bytes.length
  if(bytes.includes(png)||code.includes(png.toString("base64")))skin=true
  if(/\.map$|steve\.png/i.test(f.name)||code.includes(process.cwd())||code.includes("127.0.0.1:1420"))throw Error("Unexpected development content")
}
if(!skin)throw Error("Expected the default skin")
console.log("Distribution assets verified:",files.length,"files,",size,"bytes")
