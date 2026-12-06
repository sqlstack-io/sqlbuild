import os


def note(name):
    """Note that the node `name` ran."""
    with open(os.environ["CALLS_FILE"], "a") as calls:
        calls.write(name + "\n")
