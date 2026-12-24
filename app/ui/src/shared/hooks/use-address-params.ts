import { useCallback, useLayoutEffect, useRef } from "react";
import { type NavigateOptions, useSearchParams } from "react-router";

type Change = (now: URLSearchParams) => URLSearchParams;

/**
 * The choices a page keeps in its address, and the way to change them. The router starts a change from
 * the address its caller was drawn with; this one starts from the address as it stands when it is
 * called, so an action offered a while ago, or a second change in the same moment, undoes no other choice.
 */
export const useAddressParams = (): readonly [URLSearchParams, (change: Change, options?: NavigateOptions) => void] => {
  const [params, setParams] = useSearchParams();
  const now = useRef(params);
  const send = useRef(setParams);
  useLayoutEffect(() => {
    now.current = params;
    send.current = setParams;
  }, [params, setParams]);
  const change = useCallback((make: Change, options?: NavigateOptions) => {
    now.current = make(new URLSearchParams(now.current));
    send.current(now.current, options);
  }, []);
  return [params, change];
};
