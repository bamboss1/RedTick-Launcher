import {tr} from "./locale"
import { useEffect, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { Activity, ArrowRight, Check, Image, Moon, RefreshCw, RotateCcw, Scale } from "lucide-react"
import type { Profile } from "./Profiles"
import "./settings.css"

type Fields = (string | null)[]
type Video = {
  exists: boolean
  revision: string
  current: Fields
  presets: Fields[]
  undo: Fields | null
  conflicts: number
  depth: number
}
const modes = [
  ["balanced", "均衡", Scale, "适合日常探索，保留实体阴影，减少粒子数量。"],
  ["performance", "性能优先", Activity, "缩短视距并关闭实体阴影，优先保证操作流畅。实际帧率取决于硬件和场景。"],
  ["quality", "画质优先", Image, "扩大可视范围并显示全部粒子，可能增加显卡负担。"],
  ["afk", "挂机", Moon, "持续限制为 30 FPS，包括前台游戏。恢复正常游玩前请切换方案或撤销。"]
] as const
const keys = ["渲染距离", "帧率上限", "粒子效果", "实体阴影"]
function display(index: number, value: string | null) {
  if (value === null) return tr("游戏默认")
  if (index === 0) return value + tr(" 区块")
  if (index === 1) return value === "260" ? tr("不限") : value + " FPS"
  if (index === 2) return tr(["全部", "减少", "最少"][Number(value)])
  return value === "true" ? tr("开启") : tr("关闭")
}

export function Settings({ profile }: { profile: Profile }) {
  return <VideoSettings key={profile.id} profile={profile} />
}

function VideoSettings({ profile }: { profile: Profile }) {
  const [video, setVideo] = useState<Video | null>(null)
  const [choice, choose] = useState(0)
  const [busy, lock] = useState("")
  const [error, fail] = useState("")
  const [success, done] = useState("")
  const undo = choice < 0
  const target = undo ? video?.undo : video?.presets[choice]
  const changes = target?.filter((value, i) => value !== video?.current[i]).length ?? 0

  async function request(write = false) {
    if (busy) return
    const action = write ? undo ? "undo" : modes[choice][0] : null
    lock(write ? tr("正在保存…") : tr("正在读取…"))
    done(""); fail("")
    try {
      const next = await invoke<Video>("video_settings", {
        id: profile.id, action, revision: write ? video?.revision : null
      })
      setVideo(next)
      if (write) {
        done(undo ? changes ? tr("已撤销上次调整，保留了之后手动修改的项目。") : tr("已跳过这一步，画面设置保持不变。") : tr("已保存「") + tr(modes[choice][1]) + tr("」设置，下次进入游戏时生效。"))
        if (undo) choose(0)
      } else if (undo && !next.undo) choose(0)
    } catch (reason) {
      fail(String(reason))
      if (!write) setVideo(null)
    } finally { lock("") }
  }
  useEffect(() => { void request() }, [])

  function preview(index: number) {
    choose(index)
    done(""); fail("")
  }

  return <section className="panel content video-settings">
    <div className="row">
      <div className="grow"><h3>{tr("画面预设")}</h3>
        <p>{tr("仅调整「")}{profile.name}{tr("」的画面，保留最近 12 次记录。模拟距离、游戏规则和键位保持不变。")}</p>
      </div>
      <button disabled={!!busy} onClick={() => void request()}><RefreshCw />{tr("刷新")}</button>
    </div>
    <div className="modes">
      {modes.map(([mode, title, Icon], index) => <button key={mode} className="soft" aria-pressed={index === choice}
        disabled={!!busy} onClick={() => preview(index)}><Icon />{tr(title)}</button>)}
    </div>
    {video && target && <>
      <p className={choice===3||undo&&video.conflicts>0?"warn":undefined}>
        {undo ? video.conflicts ? tr("撤销时将保留后来手动修改的 ")+video.conflicts+tr(" 项。") : tr("撤销会保留后来手动修改的项目。") : tr(modes[choice][3])}
      </p>
      <dl className="video-options">
        {keys.map((key, index) => {
          const current = video.current[index]
          const value = target[index]
          return <div key={key}>
            <dt>{tr(key)}</dt>
            <dd><span>{display(index, current)}</span>
              {value !== current && <span className="ok"><ArrowRight />{display(index, value)}</span>}</dd>
          </div>
        })}
      </dl>
      <div className="row video-action">
        {!!video.depth && <button disabled={!!busy} onClick={() => preview(undo ? 0 : -1)}>
          <RotateCcw />{undo ? tr("返回方案") : tr("预览撤销（可撤销 ") + video.depth + tr(" 步）")}
        </button>}
        <button disabled={!!busy || (!undo && changes === 0)} onClick={() => void request(true)}><Check />
          {undo ? changes ? tr("确认撤销") : tr("跳过这条记录") : changes === 0 ? tr("当前设置无需更改") : tr("备份并应用 ") + changes + tr(" 项")}
        </button>
      </div>
      <small>{tr("请先退出游戏。")}{!video.exists && tr("首次应用会创建 options.txt。")}</small>
    </>}
    {busy && <p role="status">{tr(busy)}</p>}
    {success && <p role="status" className="ok">{tr(success)}</p>}
    {error && <p role="alert">{tr(error)}</p>}
  </section>
}
