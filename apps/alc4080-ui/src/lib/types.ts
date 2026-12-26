export interface AudioFormat {
  sampleRateHz: number;
  bitsPerSample: number;
  channels: number;
  validBitsPerSample: number | null;
}

export interface PinInfo {
  index: number;
  nid: number;
  cfg: number;
  caps: number;
  effectiveCfg: number;
  statusFlags: number;
  plugged: boolean;
  cfgModified: boolean;
  connectivity: string;
  location: string;
  defaultDevice: string;
  connectionType: string;
  color: string;
  association: number;
  sequence: number;
  rawStatusHex: string;
}

export interface DriverInfo {
  backend: string;
  interfaceName: string;
  devicePath: string;
  codecVendorId: number | null;
  codecDeviceId: number | null;
  usbVid: number | null;
  usbPid: number | null;
  bcdDevice: number | null;
  pinCount: number;
  headsetDetectComplete: number | null;
  speakerBalanceDb: [number, number] | null;
  prop13: number | null;
  prop19Nonzero: [string, string][];
  prop4cLen: number | null;
  prop4cPreview: string | null;
  uajWidgets: [number, number, number] | null;
  hdaBridgeAvailable: boolean | null;
  ioctl220c04Hex: string | null;
  ioctl220c04Dwords: number[];
  ioctl220c1c: number | null;
  hwAmpHpTier: number | null;
  hwAmpLineTier: number | null;
  essFilterMode: number | null;
  eca1Prop16: number | null;
  driverVersion: string | null;
  driverDate: string | null;
  infPath: string | null;
  driverFile: string | null;
  ampLevelReg: number | null;
  disFpjdReg: number | null;
  disableSmartAmpReg: number | null;
}

export interface EndpointVolume {
  scalar: number;
  percent: number;
  db: number;
  muted: boolean;
  minDb: number;
  maxDb: number;
  stepDb: number;
  channelCount: number;
  balance: number | null;
  channels: [number, number] | null;
}

export interface EndpointInfo {
  id: string;
  name: string;
  flow: string;
  state: number;
  isDefault: boolean;
  volume: EndpointVolume | null;
  deviceFormat: AudioFormat | null;
  mixFormat: AudioFormat | null;
  supportedRatesHz: number[];
  apos: string[];
  impedanceOhms: number | null;
  asusAmpLevel: number | null;
  headphonePowerIndex: number | null;
  headphoneMode: number | null;
  recBoostVolume: number | null;
  eqEnabled: number | null;
  loudnessEqEnabled: number | null;
  eqBypassingRealtek: boolean;
  fxValueCount: number;
}

export interface EqFilter {
  index: number;
  enabled: boolean;
  filterType: string;
  freqHz: number;
  gainDb: number;
  q: number;
}

export interface EqPresetInfo {
  name: string;
  fileName: string;
}

export interface EqApoStatus {
  installed: boolean;
  installPath: string | null;
  configPath: string | null;
  deviceSelectorPath: string | null;
  activeOnEndpoints: string[];
  apoMode: string | null;
  configIncludesPeace: boolean;
  eqEnabled: boolean;
  activeFile: string | null;
  preampDb: number;
  filters: EqFilter[];
  presets: EqPresetInfo[];
}

export interface Uac2StreamSpec {
  clockId: number;
  name: string;
  direction: string;
  channels: number;
  terminalId: number;
  featureUnitId: number;
  dbMin: number | null;
  dbMax: number | null;
  dbStep: number | null;
  controls: string;
  sampleRatesHz: number[];
}

export interface DeviceSnapshot {
  connected: boolean;
  platform: string;
  error: string | null;
  driver: DriverInfo | null;
  pins: PinInfo[];
  endpoints: EndpointInfo[];
  uac2Specs: Uac2StreamSpec[];
  notes: string[];
}
