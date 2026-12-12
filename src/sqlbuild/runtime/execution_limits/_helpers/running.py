"""What a termination cancels process-wide: connections running a statement, and Python steps."""

from sqlbuild.runtime.execution_limits.classes.active_connections import ActiveConnections
from sqlbuild.runtime.execution_limits.classes.step_cancellations import StepCancellations

running_statements: ActiveConnections = ActiveConnections()
running_steps: StepCancellations = StepCancellations()
