export type KeyValues = Pick<Storage, "getItem" | "setItem" | "removeItem">;

/** Lost on reload. For tests, and for a browser that refuses localStorage. */
export function memoryStorage(): KeyValues {
    const items = new Map<string, string>();
    return {
        getItem: (key) => items.get(key) ?? null,
        setItem: (key, value) => void items.set(key, value),
        removeItem: (key) => void items.delete(key),
    };
}

/** Reading `localStorage` throws when site data is blocked. */
export function browserStorage(): KeyValues {
    try {
        return localStorage;
    } catch {
        return memoryStorage();
    }
}
