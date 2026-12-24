export interface MultivariateField {
  columnId: string;
  name: string;
  type: "continuous" | "nominal" | "ordinal";
}

export function multivariateRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

export function multivariateKeys(value: Record<string, unknown>, keys: readonly string[]): boolean {
  return Object.keys(value).length === keys.length && keys.every((key) => Object.prototype.hasOwnProperty.call(value, key));
}

export function isMultivariateField(value: unknown): value is MultivariateField {
  return multivariateRecord(value) && multivariateKeys(value, ["columnId", "name", "type"])
    && typeof value.columnId === "string" && !!value.columnId.trim()
    && typeof value.name === "string" && !!value.name.trim()
    && (value.type === "continuous" || value.type === "nominal" || value.type === "ordinal");
}
