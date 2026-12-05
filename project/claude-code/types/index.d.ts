// owldex の hooks の module が $.state に持つ値。
export type UiUrl = string | null

declare module 'claude-code' {
  interface PluginState {
    owldex: {
      /** ステータスラインに出す UI の URL。常駐プロセスが動いていなければ null。 */
      uiUrl: UiUrl
    }
  }
}
