import { createElement } from "react"

// Keep native selection and keyboard behavior while truncating only the
// closed field. The picker always shows the full name and version.
export function SelectValue(){
  if(typeof CSS==="undefined"||!CSS.supports("appearance","base-select")||
    !CSS.supports("selector(select::picker(select))"))return null
  return <button className="select-value" type="button">{createElement("selectedcontent")}</button>
}
