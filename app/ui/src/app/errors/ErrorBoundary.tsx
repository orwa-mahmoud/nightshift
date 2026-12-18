import { reportError } from "@shared/api/report-error";
import { Component, type ErrorInfo, type ReactNode } from "react";

interface Props {
  /** What shows instead of the children once they fail; `retry` renders them again. */
  readonly fallback: (retry: () => void) => ReactNode;
  readonly where: string;
  readonly children: ReactNode;
}

interface State {
  readonly failed: boolean;
}

/** Catches a part of the screen that throws, logs the full error, and shows the fallback in its place. */
export class ErrorBoundary extends Component<Props, State> {
  override state: State = { failed: false };

  static getDerivedStateFromError(): State {
    return { failed: true };
  }

  override componentDidCatch(error: Error, info: ErrorInfo): void {
    reportError(Object.assign(error, { componentStack: info.componentStack }), this.props.where);
  }

  override render(): ReactNode {
    if (this.state.failed) return this.props.fallback(() => { this.setState({ failed: false }); });
    return this.props.children;
  }
}
