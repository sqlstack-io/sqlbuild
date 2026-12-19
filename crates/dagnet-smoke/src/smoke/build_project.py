"""One-slot host for Dagnet's Python engine, run with site packages disabled."""

import json
import runpy
import sys
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path
from queue import Queue

# Load only this package. Adding the source root would expose sibling products too.
package = Path(__file__).resolve().parents[4] / "src" / "dagnet" / "__init__.py"
spec = spec_from_file_location("dagnet", package)
sys.modules["dagnet"] = module_from_spec(spec)
spec.loader.exec_module(sys.modules["dagnet"])

from dagnet.engine.classes.dag_engine import DagEngine  # noqa: E402
from dagnet.engine.models import EngineGraph, EngineLimits  # noqa: E402


class LocalBuild:
    def __init__(self, plan, project):
        self.project = project
        self.values = {}
        self.dependencies = dict(plan["upstream"])
        for name, kind in plan["kinds"].items():
            node = project[name]
            declared = [dep.__name__ for dep in getattr(node, "depends_on", ())]
            if node.kind != kind or declared != self.dependencies[name]:
                raise ValueError(f"declarations changed after planning: {name}")
        slots = Queue()
        slots.put(project["provider"]())
        self.engine = DagEngine(
            host=self,
            runners=({"asset": self.asset, "check": self.check}, plan["kinds"].__getitem__),
            slots=slots,
            recovery=self,
            graph=EngineGraph(frozenset(plan["order"]), dict(plan["downstream"]).__getitem__),
            limits=EngineLimits(1, {}, {}),
            claims=(None, str),
            failure=RuntimeError,
        )
        self.engine.start(
            waits={name: len(deps) for name, deps in self.dependencies.items()},
            pass_through=frozenset(),
        )
        self.engine.seed(plan["order"])

    def asset(self, *, key, slot):
        return self.project[key](slot, *(self.values[dep] for dep in self.dependencies[key]))

    def check(self, *, key, slot):
        if self.asset(key=key, slot=slot) is not True:
            raise ValueError(f"check failed: {key}")
        return True

    def complete(self, *, key, result):
        self.values[key] = result
        self.engine.mark_complete(key)

    def usable(self, connection):
        return connection

    def holds(self, key):
        return False

    def pre_dispatch(self, key):
        return True

    def release_claims(self, keys):
        pass

    def scheduler_failure(self, *, step, error, key=None):
        return RuntimeError(f"{step}: {error}")


if __name__ == "__main__":
    build = LocalBuild(json.load(sys.stdin), runpy.run_path("project.py"))
    build.engine.run_serial()
    if build.engine.completed != build.engine.selected:
        raise RuntimeError("build left nodes unfinished")
    print(json.dumps(build.values))
