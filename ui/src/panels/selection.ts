/** 中栏当前选中项；内容区据此展示。按名字/命令文本引用，列表刷新后内容跟着更新。 */
export type Selection = { kind: "task"; name: string } | { kind: "history"; cmd: string } | null;
