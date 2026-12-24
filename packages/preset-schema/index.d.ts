export interface Issue {
  at: string;
  message: string;
}
export interface Param {
  id: string;
  label: string;
  unit: string;
  min: number;
  max: number;
  default: number;
  neutral: number | null;
  curve: { type: 'linear' | 'log' } | { type: 'choice'; options: string[] };
  help: string;
}
export interface Stage {
  id: string;
  label: string;
  summary: string;
  params: Param[];
}
export declare const spec: { engine: number; schema: number; max_stages: number; stages: Stage[] };
export declare const MAX_BYTES: number;
/** Returns a list of problems, empty if the preset is valid. */
export declare function validate(input: string | object): Issue[];
