// Claude Code のステータスラインに、そのセッションの worktree の UI の URL を出す。
// 常駐プロセスの daemon.json を読むだけで、常駐プロセスを起動しない。動いていなければ何も出さない。
// ステータスラインのコマンドの出力は変えず、その下に 1 行を足す。
import { atom, read, update } from 'claude-code'
import type { Register } from 'claude-code'

import type { UiUrl } from '../types'

/** daemon.json を読み直す間隔。常駐プロセスはセッションの開始と並んで起動する。 */
const INTERVAL_MS = 2000

/** UI の目立たせる色（app.css の --accent と同じ）。 */
const ACCENT = '#2f6fed'

const uiUrl = atom({ plugin: 'owldex', key: 'uiUrl' } as const, null as UiUrl)

type Repo = { common: string; root: string; name: string | undefined }

/**
 * 常駐プロセスの daemon.json の場所。本体と同じく、git の共通ディレクトリの SHA-256 で
 * OS の一時ディレクトリ（`temp`）の下を決める。
 */
export const daemonPath = async (common: string, temp: string) => {
  const bytes = new TextEncoder().encode(common.replace(/\\/g, '/'))
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))
  const hash = [...digest].map(b => b.toString(16).padStart(2, '0')).join('')
  return `${temp.replace(/[\\/]+$/, '')}/owldex-${hash}/daemon.json`
}

export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    const result = await next(e)
    let dir: string | undefined
    let repo: Repo | undefined

    // worktree の git の共通ディレクトリと名前を決める。リポジトリの外なら undefined。
    const locate = async (cwd: string): Promise<Repo | undefined> => {
      const ran = await $.process.run(
        ['git', 'rev-parse', '--path-format=absolute', '--git-common-dir', '--git-dir', '--show-toplevel'],
        { cwd },
      )
      if (ran.exitCode !== 0) return undefined
      const [common, gitDir, root] = ran.stdout.trim().split(/\r?\n/)
      if (!common || !gitDir || !root) return undefined
      // ほかの worktree の git のディレクトリは <共通ディレクトリ>/worktrees/<名前> にある。
      const name = gitDir === common ? undefined : gitDir.split('/').pop()
      return { common, root, name }
    }

    // 本体（Rust の std::env::temp_dir）と同じ順で、OS の一時ディレクトリを決める。
    const tempDir = async (windows: boolean): Promise<string> => {
      if (!windows) return (await $.env.get('TMPDIR')) ?? '/tmp'
      return (
        (await $.env.get('TMP')) ??
        (await $.env.get('TEMP')) ??
        (await $.env.get('USERPROFILE')) ??
        (await $.env.get('SystemRoot')) ??
        'C:\\Windows'
      )
    }

    const urlOf = async ({ common, root, name }: Repo): Promise<string | null> => {
      let port: unknown
      try {
        await $.fs.read(`${root}/docs/owldex.toml`)
        const temp = await tempDir(/^[A-Za-z]:/.test(common))
        port = JSON.parse(await $.fs.read(await daemonPath(common, temp))).port
      } catch {
        return null
      }
      if (typeof port !== 'number') return null
      const prefix = name === undefined ? '' : `/w/${encodeURIComponent(name)}`
      return `http://127.0.0.1:${port}${prefix}/`
    }

    const refresh = async () => {
      const root = await $.session.root()
      if (root !== dir) {
        dir = root
        repo = await locate(root)
      }
      const url = repo ? await urlOf(repo) : null
      if (url !== (await read($, uiUrl))) await update($, uiUrl, () => url)
    }

    await refresh().catch(() => {})
    $.clock.every(INTERVAL_MS, () => {
      refresh().catch(() => {})
    })
    return result
  })

  on('ui.render', { component: 'StatusLine' }, async ($, e, next) => {
    const url = await read($, uiUrl)
    if (url === null || e.props.maxRows < 1) return next(e)
    const { Box, Text, Link } = $.ui.resolve(e)
    const row = (
      <Box flexDirection="row">
        <Text backgroundColor={ACCENT} color="#ffffff" bold>
          {' owldex '}
        </Text>
        <Text> </Text>
        <Link href={url} />
      </Box>
    )
    if (e.props.text === null) return row
    return (
      <Box flexDirection="column">
        {await next(e)}
        {row}
      </Box>
    )
  })
}
