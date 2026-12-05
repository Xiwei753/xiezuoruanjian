// ─── Wire Decode Support ───
// Issue #1077：Core 线路解码的共享基础模块。
//
// 生成的 decoder（codec/*WireDecoders.ets 的生成块）与保留的手写业务适配都只
// 通过这里的 helper 读取 JSON：对象/数组/标量、必填/可空/可缺席、字段路径错误
// 只有一份实现，不再逐域复制相同的 typeof / undefined 检查。
//
// 三个前缀对应 Core serde 的三种线路语义：
// - `req*`：键一定出现且值非 null（Core 未标 skip_serializing_if 的非 Option 字段）；
// - `null*`：键一定出现，值是 T 或 null（未标 skip 的 Option<T>）；
// - `opt*`：键可以缺席（skip_serializing_if = Option::is_none / Vec::is_empty）；
//   缺席返回 undefined，显式 null 属于契约错误。
//
// 所有 helper 都返回 DecodeResult，调用方据此把错误统一包成 SCHEMA_MISMATCH，
// 错误信息带字段名，嵌套 decoder 再补自己的路径。

export interface DecodeResult<T> {
  ok: boolean
  value?: T
  error?: string
}

export function ok<T>(value: T): DecodeResult<T> {
  return { ok: true, value: value }
}

export function err<T>(message: string): DecodeResult<T> {
  return { ok: false, error: message }
}

function recordOf(obj: Object): Record<string, Object> | null {
  if (typeof obj !== 'object' || obj === null || Array.isArray(obj)) {
    return null
  }
  return obj as Record<string, Object>
}

// ─── 标量 ───

export function reqStr(obj: Object, key: string): DecodeResult<string> {
  const rec = recordOf(obj)
  if (rec === null) { return err<string>(`${key}: parent is not an object`) }
  const value: Object | undefined = rec[key]
  if (typeof value !== 'string') { return err<string>(`${key}: expected string`) }
  return ok<string>(value)
}

export function nullStr(obj: Object, key: string): DecodeResult<string | null> {
  const rec = recordOf(obj)
  if (rec === null) { return err<string | null>(`${key}: parent is not an object`) }
  const value: Object | undefined = rec[key]
  if (value === undefined) { return err<string | null>(`${key}: missing`) }
  if (value === null) { return ok<string | null>(null) }
  if (typeof value !== 'string') { return err<string | null>(`${key}: expected string or null`) }
  return ok<string | null>(value)
}

export function optStr(obj: Object, key: string): DecodeResult<string | undefined> {
  const rec = recordOf(obj)
  if (rec === null) { return err<string | undefined>(`${key}: parent is not an object`) }
  const value: Object | undefined = rec[key]
  if (value === undefined) { return ok<string | undefined>(undefined) }
  if (typeof value !== 'string') { return err<string | undefined>(`${key}: expected string or absent`) }
  return ok<string | undefined>(value)
}

export function reqNum(obj: Object, key: string): DecodeResult<number> {
  const rec = recordOf(obj)
  if (rec === null) { return err<number>(`${key}: parent is not an object`) }
  const value: Object | undefined = rec[key]
  if (typeof value !== 'number') { return err<number>(`${key}: expected number`) }
  return ok<number>(value)
}

export function nullNum(obj: Object, key: string): DecodeResult<number | null> {
  const rec = recordOf(obj)
  if (rec === null) { return err<number | null>(`${key}: parent is not an object`) }
  const value: Object | undefined = rec[key]
  if (value === undefined) { return err<number | null>(`${key}: missing`) }
  if (value === null) { return ok<number | null>(null) }
  if (typeof value !== 'number') { return err<number | null>(`${key}: expected number or null`) }
  return ok<number | null>(value)
}

export function optNum(obj: Object, key: string): DecodeResult<number | undefined> {
  const rec = recordOf(obj)
  if (rec === null) { return err<number | undefined>(`${key}: parent is not an object`) }
  const value: Object | undefined = rec[key]
  if (value === undefined) { return ok<number | undefined>(undefined) }
  if (typeof value !== 'number') { return err<number | undefined>(`${key}: expected number or absent`) }
  return ok<number | undefined>(value)
}

export function reqBool(obj: Object, key: string): DecodeResult<boolean> {
  const rec = recordOf(obj)
  if (rec === null) { return err<boolean>(`${key}: parent is not an object`) }
  const value: Object | undefined = rec[key]
  if (typeof value !== 'boolean') { return err<boolean>(`${key}: expected boolean`) }
  return ok<boolean>(value)
}

export function optBool(obj: Object, key: string): DecodeResult<boolean | undefined> {
  const rec = recordOf(obj)
  if (rec === null) { return err<boolean | undefined>(`${key}: parent is not an object`) }
  const value: Object | undefined = rec[key]
  if (value === undefined) { return ok<boolean | undefined>(undefined) }
  if (typeof value !== 'boolean') { return err<boolean | undefined>(`${key}: expected boolean or absent`) }
  return ok<boolean | undefined>(value)
}

// ─── 对象 ───

export function reqObj(obj: Object, key: string): DecodeResult<Object> {
  const rec = recordOf(obj)
  if (rec === null) { return err<Object>(`${key}: parent is not an object`) }
  const value: Object | undefined = rec[key]
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    return err<Object>(`${key}: expected object`)
  }
  return ok<Object>(value)
}

export function nullObj(obj: Object, key: string): DecodeResult<Object | null> {
  const rec = recordOf(obj)
  if (rec === null) { return err<Object | null>(`${key}: parent is not an object`) }
  const value: Object | undefined = rec[key]
  if (value === undefined) { return err<Object | null>(`${key}: missing`) }
  if (value === null) { return ok<Object | null>(null) }
  if (typeof value !== 'object' || Array.isArray(value)) {
    return err<Object | null>(`${key}: expected object or null`)
  }
  return ok<Object | null>(value)
}

export function optObj(obj: Object, key: string): DecodeResult<Object | undefined> {
  const rec = recordOf(obj)
  if (rec === null) { return err<Object | undefined>(`${key}: parent is not an object`) }
  const value: Object | undefined = rec[key]
  if (value === undefined) { return ok<Object | undefined>(undefined) }
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    return err<Object | undefined>(`${key}: expected object or absent`)
  }
  return ok<Object | undefined>(value)
}

// ─── 数组 ───

export function reqArray(obj: Object, key: string): DecodeResult<Object[]> {
  const rec = recordOf(obj)
  if (rec === null) { return err<Object[]>(`${key}: parent is not an object`) }
  const value: Object | undefined = rec[key]
  if (!Array.isArray(value)) { return err<Object[]>(`${key}: expected array`) }
  return ok<Object[]>(value as Object[])
}

export function nullArray(obj: Object, key: string): DecodeResult<Object[] | null> {
  const rec = recordOf(obj)
  if (rec === null) { return err<Object[] | null>(`${key}: parent is not an object`) }
  const value: Object | undefined = rec[key]
  if (value === undefined) { return err<Object[] | null>(`${key}: missing`) }
  if (value === null) { return ok<Object[] | null>(null) }
  if (!Array.isArray(value)) { return err<Object[] | null>(`${key}: expected array or null`) }
  return ok<Object[] | null>(value as Object[])
}

export function optArray(obj: Object, key: string): DecodeResult<Object[] | undefined> {
  const rec = recordOf(obj)
  if (rec === null) { return err<Object[] | undefined>(`${key}: parent is not an object`) }
  const value: Object | undefined = rec[key]
  if (value === undefined) { return ok<Object[] | undefined>(undefined) }
  if (!Array.isArray(value)) { return err<Object[] | undefined>(`${key}: expected array or absent`) }
  return ok<Object[] | undefined>(value as Object[])
}

function scalarArray<T>(values: Object[], typeName: string, check: (value: Object) => boolean): DecodeResult<T[]> {
  const out: T[] = []
  for (let i = 0; i < values.length; i++) {
    if (!check(values[i])) { return err<T[]>(`${typeName}[${i}]: wrong element type`) }
    out.push(values[i] as T)
  }
  return ok<T[]>(out)
}

function isString(value: Object): boolean { return typeof value === 'string' }
function isNumber(value: Object): boolean { return typeof value === 'number' }

export function reqStrArray(obj: Object, key: string): DecodeResult<string[]> {
  const raw = reqArray(obj, key)
  if (!raw.ok || raw.value === undefined) { return err<string[]>(raw.error ?? `${key}: expected array`) }
  return scalarArray<string>(raw.value, key, isString)
}

export function nullStrArray(obj: Object, key: string): DecodeResult<string[] | null> {
  const raw = nullArray(obj, key)
  if (!raw.ok) { return err<string[] | null>(raw.error ?? `${key}: expected array or null`) }
  if (raw.value === null || raw.value === undefined) { return ok<string[] | null>(null) }
  const decoded = scalarArray<string>(raw.value, key, isString)
  if (!decoded.ok || decoded.value === undefined) { return err<string[] | null>(decoded.error ?? 'invalid array') }
  return ok<string[] | null>(decoded.value)
}

export function optStrArray(obj: Object, key: string): DecodeResult<string[] | undefined> {
  const raw = optArray(obj, key)
  if (!raw.ok) { return err<string[] | undefined>(raw.error ?? `${key}: expected array or absent`) }
  if (raw.value === undefined) { return ok<string[] | undefined>(undefined) }
  const decoded = scalarArray<string>(raw.value, key, isString)
  if (!decoded.ok || decoded.value === undefined) { return err<string[] | undefined>(decoded.error ?? 'invalid array') }
  return ok<string[] | undefined>(decoded.value)
}

export function reqNumArray(obj: Object, key: string): DecodeResult<number[]> {
  const raw = reqArray(obj, key)
  if (!raw.ok || raw.value === undefined) { return err<number[]>(raw.error ?? `${key}: expected array`) }
  return scalarArray<number>(raw.value, key, isNumber)
}

export function nullNumArray(obj: Object, key: string): DecodeResult<number[] | null> {
  const raw = nullArray(obj, key)
  if (!raw.ok) { return err<number[] | null>(raw.error ?? `${key}: expected array or null`) }
  if (raw.value === null || raw.value === undefined) { return ok<number[] | null>(null) }
  const decoded = scalarArray<number>(raw.value, key, isNumber)
  if (!decoded.ok || decoded.value === undefined) { return err<number[] | null>(decoded.error ?? 'invalid array') }
  return ok<number[] | null>(decoded.value)
}

export function optNumArray(obj: Object, key: string): DecodeResult<number[] | undefined> {
  const raw = optArray(obj, key)
  if (!raw.ok) { return err<number[] | undefined>(raw.error ?? `${key}: expected array or absent`) }
  if (raw.value === undefined) { return ok<number[] | undefined>(undefined) }
  const decoded = scalarArray<number>(raw.value, key, isNumber)
  if (!decoded.ok || decoded.value === undefined) { return err<number[] | undefined>(decoded.error ?? 'invalid array') }
  return ok<number[] | undefined>(decoded.value)
}

// 搜索摘要高亮范围：线格式是 `[start, end]` 二元组数组。
export function decodeNumberTuple(value: Object, path: string): DecodeResult<number[]> {
  if (!Array.isArray(value)) { return err<number[]>(`${path}: expected tuple`) }
  const src: Object[] = value as Object[]
  const out: number[] = []
  for (let i = 0; i < src.length; i++) {
    if (typeof src[i] !== 'number') { return err<number[]>(`${path}[${i}]: expected number`) }
    out.push(src[i] as number)
  }
  return ok<number[]>(out)
}

// ─── 兼容入口（既有调用点） ───

export function decodeArray<T>(data: Object, decodeItem: (item: Object) => DecodeResult<T>, typeName: string): DecodeResult<T[]> {
  if (!Array.isArray(data)) { return err<T[]>(`expected array for ${typeName}`) }
  const src: Object[] = data as Object[]
  const arr: T[] = []
  for (let i = 0; i < src.length; i++) {
    const itemR: DecodeResult<T> = decodeItem(src[i])
    if (!itemR.ok || itemR.value === undefined) {
      return err<T[]>(`${typeName}[${i}]: ${itemR.error ?? 'decode failed'}`)
    }
    arr.push(itemR.value)
  }
  return ok<T[]>(arr)
}

export function decodeOptional<T>(data: Object, key: string, decodeItem: (item: Object) => DecodeResult<T>): DecodeResult<T | null> {
  const innerR = nullObj(data, key)
  if (!innerR.ok) { return err<T | null>(`${key}: ${innerR.error ?? 'decode failed'}`) }
  if (innerR.value === null || innerR.value === undefined) { return ok<T | null>(null) }
  const decoded: DecodeResult<T> = decodeItem(innerR.value)
  if (!decoded.ok || decoded.value === undefined) {
    return err<T | null>(`${key}: ${decoded.error ?? 'decode failed'}`)
  }
  return ok<T | null>(decoded.value)
}
